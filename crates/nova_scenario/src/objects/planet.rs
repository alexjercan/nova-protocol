//! The planet SCENARIO OBJECT: an authored world with a gravity well.
//!
//! `planet_type` owns what a world is made of and `planet_surface` owns the
//! shape and the material. This module is the third piece: the components a
//! spawned planet carries, the well it becomes, and the plugin that draws it.
//!
//! # Why this is not just an asteroid with a nicer material
//!
//! An asteroid's `radius` is a DESIGNATION. Its noise mesh reaches several
//! times past the unit sphere, so the geometric [`BodyRadius`] the sim
//! actually measures from is `radius * unit_extent`, with `unit_extent`
//! somewhere in `[3.5, 6.0]` depending on the seed
//! ([`ASTEROID_GEOMETRIC_FACTOR_MIN`](super::asteroid::ASTEROID_GEOMETRIC_FACTOR_MIN)).
//!
//! A planet is a sphere. Its mesh spans `1 - relief` to `1 + relief` around
//! the unit sphere, so its `unit_extent` is `1 + relief` - call it 1.05. The
//! DERIVATION is identical; the mesh is not. Porting a rock to a planet
//! therefore means porting its derived body radius, not the number in its
//! config, or the well, the sphere of influence and every orbit ring inside it
//! shrink by a factor of five. See `PLANETOID_BODY_RADIUS` in
//! `nova_authoring`'s stage builders for the authored consequence.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_hud::prelude::*;
use nova_ship::prelude::*;

use super::{planet_surface::prelude::*, planet_type::prelude::*};

/// What the crate root re-exports for this module.
pub mod prelude {
    pub use super::{
        planet_scenario_object, planet_scenario_object_prepared, prepare_planet, PlanetMarker,
        PlanetMass, PlanetPlugin, PlanetRadius, PlanetRenderBody, PreparedPlanet,
    };
}

/// On the root of an authored planet.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct PlanetMarker;

/// The authored MEAN radius, in world units. The geometric surface is the
/// separately derived [`BodyRadius`], which is this times `1 + relief`.
#[derive(Component, Clone, Copy, Debug, Deref, Reflect)]
#[reflect(Component)]
pub struct PlanetRadius(pub f32);

/// The authored well strength. Required: a planet is always a static gravity
/// well, at any radius, so there is no global default mass to fall back to.
#[derive(Component, Clone, Copy, Debug, Deref, Reflect)]
#[reflect(Component)]
pub struct PlanetMass(pub f32);

/// Marks the planet body and holds the prepared draw until the renderer takes it.
#[derive(Component, Debug)]
pub struct PlanetRenderBody(Option<PlanetVisual>);

/// Signature per meter of a planet's body radius.
///
/// Ten: a world is not a big rock, it is the horizon, and the model says so
/// rather than leaving a planet to share the rock curve and go quiet at
/// range. What is actually lockable at the distance this buys is then the
/// observer's own [`SensorRange`](nova_ship::prelude::SensorRange) cap.
const PLANET_SIGNATURE_PER_RADIUS: f32 = 10.0;

/// The world-free half of a planet: the config it answers for and the surface
/// drawn, meshed and dressed from it.
///
/// This is where a world's spawn cost lives. [`PlanetVisual::build`] needs no
/// `World`, no assets and no commands, so a caller that cannot afford it
/// inside a frame - a streamed world bringing up a sector that owns a
/// planetoid - can produce one on `AsyncComputeTaskPool` and hand the result
/// to [`planet_scenario_object_prepared`]. [`planet_scenario_object`] is the
/// same work done inline.
///
/// The config travels WITH the visual rather than beside it, unlike
/// [`PreparedAsteroid`](super::asteroid::PreparedAsteroid):
/// a planet's radius, relief and seed are the only inputs the surface is drawn
/// from, so carrying both halves in one value is what makes a mismatched pair
/// unrepresentable instead of merely refused.
#[derive(Clone, Debug)]
pub struct PreparedPlanet {
    /// The config the surface was drawn for.
    config: PlanetConfig,
    /// The drawn surface: mesh, material and the bands behind them.
    visual: PlanetVisual,
}

/// Draw, mesh and dress one planet's surface.
///
/// PURE: the same config gives the same surface, on any thread, in any order,
/// with nothing live. That is what makes it safe to run on a worker.
///
/// The subdivision count comes off the DERIVED body radius, so a world is
/// meshed to the facet size it is actually seen at rather than to a constant.
pub fn prepare_planet(config: PlanetConfig) -> PreparedPlanet {
    let visual = PlanetVisual::build(&config, planet_subdivisions(config.body_radius()));
    PreparedPlanet { config, visual }
}

/// Build one authored planet on `entity`.
///
/// Prepares the surface inline and hands it straight to
/// [`planet_scenario_object_prepared`], so an authored scenario object spawns
/// in one call and in one command batch. A caller that wants the meshing off
/// the frame prepares first.
pub fn planet_scenario_object(entity: &mut EntityCommands, config: PlanetConfig) {
    planet_scenario_object_prepared(entity, prepare_planet(config));
}

/// Build one planet on `entity` from a surface someone else already drew.
///
/// Takes an [`EntityCommands`] rather than returning a bundle, for the same
/// reason [`asteroid_scenario_object`](super::asteroid::asteroid_scenario_object)
/// does: the collider child has to land in the same command batch as the
/// root's `RigidBody`, or avian computes the mass twice.
pub fn planet_scenario_object_prepared(entity: &mut EntityCommands, prepared: PreparedPlanet) {
    let PreparedPlanet { config, visual } = prepared;

    let radius = config.radius.to_engine();
    let body_radius = config.body_radius().to_engine();

    entity.insert((
        PlanetMarker,
        EntityTypeName::new(PLANET_TYPE_NAME),
        PlanetRadius(radius),
        PlanetMass(config.mass),
        // A planet is stone, so a round into it sounds like stone. A gas
        // giant's cloud tops take the same sphere and the same sound. Nothing
        // here is authorable: the engine knows two substances, and a world is
        // the second one.
        ImpactSurface::Rock,
        // A world is the loudest thing a scanner ever hears: it is the one
        // body whose own size dwarfs the wave, so it returns a large multiple
        // of it and is a landmark from anywhere the sensor reaches. Measured
        // on the RELIEVED body radius, which is where a hull would touch it.
        LockSignature(
            config
                .lock_signature
                .map_or(PLANET_SIGNATURE_PER_RADIUS * body_radius, Meters::to_engine),
        ),
        InsetZoomable,
        // On rails from the spawn, so a hit cannot shove a well and drag every
        // orbit in it along. A Dynamic spawn turned Static by the well kept
        // avian's sleep clock, which slept the planet 0.5 s after each spawn,
        // so a Load, which spawns every planet again, woke them all.
        RigidBody::Static,
        TransformInterpolation,
        // The DERIVED surface. Its `Add` is what sequences the well after the
        // body is built, exactly as it does for an asteroid.
        BodyRadius(body_radius),
    ));

    entity.with_children(|parent| {
        parent.spawn((
            Transform::from_scale(Vec3::splat(radius)),
            // A SPHERE, not a convex hull off the mesh.
            //
            // The asteroid takes a hull because a rock is genuinely lumpy and
            // a trimesh cost it 21.9 ms a step against 0.10 ms as a hull. A
            // planet is smoother still: it is a sphere to within its relief,
            // a few percent. A primitive sphere needs no vertex data and no
            // hull build at all, and the error it carries is smaller than the
            // relief the mesh already exaggerates for the silhouette.
            Collider::sphere(1.0 + config.relief_fraction()),
            // A world stops radio exactly as a rock does, and for the same
            // reason a rock wears this on its hull: the scanner's ray meets
            // the COLLIDER, not the body root a lock names.
            RadarOccluder,
            PlanetRenderBody(Some(visual)),
            ConnectedTo::default(),
            ColliderDensity(1.0),
            Visibility::Inherited,
        ));
    });
}

/// Turn a planet into a gravity well once its [`BodyRadius`] lands.
///
/// The asteroid's rule, applied to a planet: strength comes from the authored
/// mass, and the SOI is measured from the GEOMETRIC body radius. The source
/// is on rails from its spawn ([`planet_scenario_object_prepared`]).
///
/// Qualification differs from a rock's and it matters. A rock without an
/// authored mass has no well. A planet's mass is required, so every planet
/// raises a well, at any radius: there is no size threshold and no default
/// mass to fall back to.
fn insert_planet_gravity_well(
    add: On<Add<BodyRadius>>,
    mut commands: Commands,
    settings: Res<GravitySettings>,
    q_planet: Query<(&BodyRadius, &PlanetMass), With<PlanetMarker>>,
) {
    let entity = add.entity;
    let Ok((body_radius, mass)) = q_planet.get(entity) else {
        return;
    };

    commands
        .entity(entity)
        .insert(GravityWell::from_mass(**mass, **body_radius, &settings));
}

/// Turn the parked [`PlanetRenderBody`] into live mesh and material handles.
fn insert_planet_render(
    add: On<Add<PlanetRenderBody>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PlanetSurfaceMaterial>>,
    mut atmospheres: ResMut<Assets<PlanetAtmosphereMaterial>>,
    mut q_body: Query<&mut PlanetRenderBody>,
) {
    let entity = add.entity;
    let mut body = q_body
        .get_mut(entity)
        .expect("planet render observer needs its body");
    let visual = body
        .0
        .take()
        .expect("planet render observer takes its draw once");
    visual.insert(
        &mut commands.entity(entity),
        &mut meshes,
        &mut materials,
        &mut atmospheres,
    );
}

/// The authored planet: its well, and (when rendering) its surface.
///
/// Named for the OBJECT, not the look -
/// [`PlanetSurfacePlugin`](super::planet_surface::PlanetSurfacePlugin) is the
/// material pipeline alone and stays separately addable, so an example can
/// draw a planet surface without spawning scenario objects.
#[derive(Default)]
pub struct PlanetPlugin {
    /// Whether to register the render path. False in a headless app.
    pub render: bool,
}

impl Plugin for PlanetPlugin {
    fn build(&self, app: &mut App) {
        trace!("PlanetPlugin: build");

        // Same reason the asteroid does it: the observer has to work in a
        // scenario-only app that never added the gravity layer.
        app.init_resource::<GravitySettings>();

        app.register_type::<PlanetMarker>()
            .register_type::<PlanetRadius>()
            .register_type::<PlanetMass>();

        app.add_observer(insert_planet_gravity_well);
        if self.render {
            app.add_plugins(PlanetSurfacePlugin);
            app.add_observer(insert_planet_render);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planet(config: PlanetConfig) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let entity = app.world_mut().spawn_empty().id();
        {
            let mut commands = app.world_mut().commands();
            let mut entity_commands = commands.entity(entity);
            planet_scenario_object(&mut entity_commands, config);
        }
        app.world_mut().flush();
        (app, entity)
    }

    /// The number the sim measures from is the OUTER surface, not the mean
    /// radius - the well clamp, the SOI and an orbit ring all read it.
    #[test]
    fn a_planet_publishes_its_outer_surface_as_the_body_radius() {
        let config = PlanetConfig::new(PlanetType::DustWorld, Meters(1_000.0), 7, 1_000.0);
        let expected = config.body_radius().to_engine();
        let (app, entity) = planet(config);

        let body = app.world().get::<BodyRadius>(entity).expect("a BodyRadius");
        assert!(
            (**body - expected).abs() < 1e-3,
            "body radius {} should be the mean radius times 1 + relief ({expected})",
            **body
        );
        assert!(
            **body > app.world().get::<PlanetRadius>(entity).expect("a radius").0,
            "the outer surface must stand above the mean radius"
        );
    }

    /// A world is a landmark: its return comes off the same relieved surface
    /// a hull would touch, and an author who names one gets that instead.
    #[test]
    fn a_world_returns_a_multiple_of_its_own_surface() {
        let config = PlanetConfig::new(PlanetType::DustWorld, Meters(1_000.0), 7, 1_000.0);
        let expected = PLANET_SIGNATURE_PER_RADIUS * config.body_radius().to_engine();
        let (app, entity) = planet(config.clone());
        assert_eq!(
            app.world().get::<LockSignature>(entity).map(|s| **s),
            Some(expected)
        );

        let authored = PlanetConfig {
            lock_signature: Some(Meters(42.0)),
            ..config
        };
        let (app, entity) = planet(authored);
        assert_eq!(
            app.world().get::<LockSignature>(entity).map(|s| **s),
            Some(Meters(42.0).to_engine()),
            "an authored signature wins over the derived one"
        );
    }

    fn prepared_planet(prepared: PreparedPlanet) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let entity = app.world_mut().spawn_empty().id();
        {
            let mut commands = app.world_mut().commands();
            let mut entity_commands = commands.entity(entity);
            planet_scenario_object_prepared(&mut entity_commands, prepared);
        }
        app.world_mut().flush();
        (app, entity)
    }

    fn drawn_surface(app: &App, entity: Entity) -> String {
        app.world()
            .get::<PlanetRenderBody>(child_of(app, entity))
            .expect("a render body")
            .0
            .as_ref()
            .expect("headless keeps the prepared draw")
            .surface
            .summary()
    }

    /// The same config draws the same world on every load, and off the frame
    /// as well as on it. Nothing on the spawn path reaches for an RNG or a
    /// clock: the authored seed is the only thing that decides which world of
    /// its type this is, and `prepare_planet` is the same draw taken
    /// somewhere else - a streamed world that meshed a different planet from
    /// the one a scenario authors would be a world nobody could reproduce.
    #[test]
    fn the_same_config_draws_the_same_world_every_load() {
        let config = PlanetConfig::new(PlanetType::IceWorld, Meters(900.0), 7, 1_000.0);
        let (first, entity) = planet(config.clone());
        let (second, other) = planet(config.clone());
        let (third, prepared) = prepared_planet(prepare_planet(config));

        assert_eq!(
            drawn_surface(&first, entity),
            drawn_surface(&second, other),
            "the same config must draw the same planet"
        );
        assert_eq!(
            drawn_surface(&first, entity),
            drawn_surface(&third, prepared),
            "a prepared planet must be the planet the inline path spawns"
        );
    }

    /// A world is cover. The marker has to ride the collider node, because
    /// the lock scanner's ray meets colliders and never the body root.
    #[test]
    fn a_planet_hull_stops_the_radar() {
        let (app, entity) = planet(PlanetConfig::new(
            PlanetType::DustWorld,
            Meters(1_000.0),
            7,
            1_000.0,
        ));

        let hull = child_of(&app, entity);
        assert!(
            app.world().get::<Collider>(hull).is_some(),
            "the child this reads must be the collider node"
        );
        assert!(
            app.world().get::<RadarOccluder>(hull).is_some(),
            "a planet has to take a lock's line of sight away, like a rock"
        );
        assert!(
            app.world().get::<RadarOccluder>(entity).is_none(),
            "the root a lock NAMES must not be what hides things behind it"
        );
    }

    /// A planet is never destructible, and no field says so: its body and
    /// collider node carry none of the carve state an asteroid's node does,
    /// so no hit can mark, erode or destroy it.
    #[test]
    fn a_planet_takes_no_damage_state() {
        let (app, entity) = planet(PlanetConfig::new(
            PlanetType::DustWorld,
            Meters(1_000.0),
            7,
            1_000.0,
        ));

        let hull = child_of(&app, entity);
        assert!(
            app.world().get::<Collider>(hull).is_some(),
            "the child this reads must be the collider node"
        );
        for body in [entity, hull] {
            assert!(app.world().get::<DamageMarks>(body).is_none());
            assert!(app.world().get::<CollisionEventsEnabled>(body).is_none());
        }
    }

    fn child_of(app: &App, parent: Entity) -> Entity {
        *app.world()
            .get::<Children>(parent)
            .expect("a render child")
            .first()
            .expect("a render child")
    }

    /// An authored mass makes a well; the body is put on rails so a hit
    /// cannot drag its sphere of influence around.
    #[test]
    fn an_authored_mass_makes_a_well_on_rails() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(PlanetPlugin { render: false });
        let entity = app.world_mut().spawn_empty().id();
        {
            let mut commands = app.world_mut().commands();
            let mut entity_commands = commands.entity(entity);
            planet_scenario_object(
                &mut entity_commands,
                PlanetConfig::new(PlanetType::BarrenRock, Meters(1_000.0), 7, 27_000.0),
            );
        }
        app.world_mut().flush();

        assert!(
            app.world().get::<GravityWell>(entity).is_some(),
            "an authored mass must raise a well"
        );
        assert!(
            matches!(
                app.world().get::<RigidBody>(entity),
                Some(RigidBody::Static)
            ),
            "a well source goes on rails"
        );
    }
}
