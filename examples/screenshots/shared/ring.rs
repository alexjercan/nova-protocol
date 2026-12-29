//! "The ring": the set the flight-computer screenshot examples are shot on,
//! plus the leg-camera rig they pose off it.
//!
//! A gravity planetoid at the origin, a rock ring outside the flight path, a
//! survey beacon over the pole, and the player's ship parked on the ring
//! radius. Everything here is the production flight stack: the helpers insert
//! the same [`Autopilot`] components the ORBIT and GOTO keybinds do and then
//! watch the phase (`Align -> Burn -> Hold`) and the telemetry; no attitude,
//! velocity, ring or trajectory is faked.
//!
//! Included by each flight producer with `#[path = "shared/ring.rs"] mod ring;`.
//! It pulls in `shared/kit.rs` ITSELF, so a producer that includes this must not
//! also include the kit by `#[path]` - two path copies of one file are two
//! distinct modules with two distinct `NearField` types.
//!
//! Sizing, so the numbers are not magic (the well math is
//! `crates/nova_gameplay/src/gravity.rs`):
//! - The body is a PLANET, so its radius is its real size: the mesh stands
//!   `1 + relief` off the mean radius, and an ice world's relief is 0.045, so
//!   an authored 900 m draws a 940.5 m surface. That derived figure is what
//!   the well, the orbit band and every framing measure from, and
//!   [`engage_orbit`] logs it. A rock in the same place would not be: an
//!   asteroid's radius is a designation its noise mesh reaches about five
//!   times past, on a factor that is re-drawn per RUN - which is what put the
//!   first cut of this scene's ring 190 m off the surface and shot a frame of
//!   nothing but rock.
//! - The orbit band runs from `1.5 * (body_radius + 1)` out to `0.9 * 0.85 *
//!   SOI`, and the SOI comes from the authored mass alone
//!   (`sqrt(mu / soi_cutoff_accel)`, 490 world units, so 4.9 km) - 1.41 to
//!   3.75 km here. [`ORBIT_RADIUS`] sits mid-band, so the explicit plan is the
//!   ring the ship actually flies and the body reads as a body rather than as
//!   terrain.
//! - The ring's circular speed is `sqrt(mu / r)`, around 140 m/s here: fast
//!   enough that the drive is lit and the hull is visibly banked into its plane,
//!   slow enough that a pinned camera keeps its subject for the length of a
//!   beat.

// Each producer includes the whole set and uses the part its shot needs; the
// unused half is not dead code, it is another shot's tool.
#![allow(
    dead_code,
    reason = "one source, many example targets: what one producer leaves unused another needs, so no single build can fulfil an expectation"
)]

#[path = "kit.rs"]
mod kit;

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_protocol::prelude::*;

/// The planetoid's scenario id.
pub const PLANETOID_ID: &str = "ring_planetoid";
/// The body's MEAN radius, and its real size: a planet's mesh stands only
/// `1 + relief` off it, so the surface the well and every framing measure from
/// is 940.5 m. Sized to sit inside the 790-1080 m the big ice ROCK this set
/// used to place happened to draw, so the framings built against that body
/// hold unchanged.
pub const PLANETOID_RADIUS: Meters = Meters(900.0);
/// Which ice world this is. A planet's seed is required, and deliberately: the
/// figures this set ships are framed against one body, so which body it is
/// cannot be a number the engine picks per run.
pub const PLANETOID_SEED: u32 = 4_711;
/// The body's mass parameter (mu), the one authored gravity number, setting
/// both the pull and the SOI (`soi = sqrt(mu / soi_cutoff_accel)`, 490 world
/// units or 4.9 km here). A gravitational parameter, not a length: it stays in
/// the engine's own scale (world units cubed per second squared), which is why
/// it carries no meter type. Sized so [`ORBIT_RADIUS`] sits mid-band on every
/// mesh seed: this set's whole subject is the flight computer flying a REAL
/// well, so a tuned-down one would be a prop.
pub const PLANETOID_MASS: f32 = 60_000.0;

/// The player ship's scenario id.
pub const PLAYER_ID: &str = "ring_player";
/// The ring the ship holds: mid-band (roughly 1.22 to 3.75 km for this body),
/// so the explicit plan below is flown as authored rather than clamped. The
/// distance is chosen off the DRAWN body, at about three and a half of its
/// radii - close enough that the planetoid fills the lower third of a framing
/// with a curved limb, far enough that it is a body and not the ground.
pub const ORBIT_RADIUS: Meters = Meters(3_200.0);
/// The ring's plane: the world horizontal, so the rock ring and the holo ring
/// are the same circle and the shots have one horizon rather than two.
pub const ORBIT_NORMAL: Vec3 = Vec3::Y;
/// Which way out of the ring the ship starts, and so WHERE ON THE RING every
/// orbit shot happens - the framings are built off the ship's own radial and
/// track, but the light rig is fixed in WORLD space, so the phase decides
/// whether the outboard cameras see a lit planetoid or a black one.
///
/// This is the rim light's horizontal direction (`shared/kit.rs` puts the rim
/// at `(3, 4, -8)`, and at 16000 lux it is the brightest lamp on the set), so
/// the cameras that sit outboard of the ship and look back in are looking down
/// the rim at the body's lit face. A run that starts a quarter turn away
/// photographs the night side: the insertion is a real burn whose duration moves
/// with the (per-run) derived body radius, so the shot phase cannot be left to
/// drift out of the light.
pub const START_RADIAL: Vec3 = Vec3::new(0.35, 0.0, -0.94);

/// Where the ship is parked before the verb takes it: on the ring, out along
/// [`START_RADIAL`].
pub fn start_position() -> Meters3 {
    Meters3(START_RADIAL.normalize() * ORBIT_RADIUS.get())
}

/// Pointing along the ring's travel direction (`normal x radial`), so the ship
/// is already squared with the track it is about to be put on rather than
/// swinging through 90 degrees on the first frame of the insertion.
pub fn start_rotation() -> Quat {
    Quat::from_rotation_arc(Vec3::NEG_Z, ORBIT_NORMAL.cross(START_RADIAL.normalize()))
}

/// The survey beacon the departure leg flies to.
pub const BEACON_ID: &str = "ring_beacon";
/// Where it sits: over the well's pole, and far enough out for a full
/// align-burn-coast-FLIP-brake profile. Polar on purpose - the ring is
/// horizontal, so a leg straight up out of it clears the body from EVERY point
/// on the ring (the closest a path from the ring to here passes the planetoid is
/// about 3 km, against a 920 m body), and the departure does not depend
/// on where in its orbit the ship happened to be when the verb changed.
pub const BEACON_POSITION: Meters3 = Meters3::new(0.0, 7_600.0, 0.0);
/// Radar signature; lock range is 30 times it (a pure ratio), so 12 km here.
/// Not needed to fly the leg - GOTO takes an entity, not a lock - but it is
/// what puts the beacon's own bracket on screen for the whole approach.
pub const BEACON_SIGNATURE: Meters = Meters(400.0);

/// Seconds the ship holds the ring before the shots, so the last of the
/// circularization wobble is out of the hull's attitude.
#[cfg(feature = "debug")]
pub const STEADY_SECS: f32 = 2.0;

/// The set: a gravity planetoid at the origin, a rock ring outside the flight
/// path, and the player's ship parked on the ring radius.
pub fn the_ring(game_assets: &GameAssets, ships: &GameShipDesigns) -> ScenarioConfig {
    // The scenario lint refuses a player mining section with no key, so the
    // tug's beam takes `V`, the key every player mining emitter uses.
    let input_mapping = BTreeMap::from([(
        nova_authoring::prelude::MINING_TUG_EMITTER_ID.to_string(),
        vec![KeyCode::KeyV.into()],
    )]);
    the_ring_with_hull(
        game_assets,
        ships,
        nova_authoring::prelude::MINING_TUG_SHIP_ID,
        input_mapping,
    )
}

/// The ring with a selected catalog hull for visual capture variants.
/// `input_mapping` must key every mining section of `hull`.
pub fn the_ring_with_hull(
    game_assets: &GameAssets,
    ships: &GameShipDesigns,
    hull: &str,
    input_mapping: BTreeMap<String, Vec<nova_input::prelude::InputSource>>,
) -> ScenarioConfig {
    // The catalog hull wears the style the game spawns it in. The bare hull is
    // a look no player sees.
    let player = styled_ship(
        PLAYER_ID,
        "Player Ship",
        start_position(),
        start_rotation(),
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping,
            docked_at: None,
        }),
        None,
        kit::catalog_ship(ships, hull),
        nova_authoring::prelude::look(hull),
    );

    // The ring debris: OUTSIDE the flight path, and small. Two rules, both
    // learned from a frame:
    // - The scatter region is an annulus centred on the origin - the same centre
    //   the orbit is - so a band overlapping the ring puts rocks in the ship's
    //   track, and a band INSIDE it walls off the one thing this set is about.
    //   Everything the camera looks inward through has to be empty.
    // - The 4.5x draw factor applies to these too, so an authored 10-30 m is a
    //   field of 45-135 m boulders. Authored small, they read as the debris the
    //   ring sweeps up rather than as a second asteroid field.
    let debris = kit::NearField {
        id_prefix: "ring_rock_",
        count: 34,
        seed: 71104,
        center: Meters3::ZERO,
        distance: (Meters(4_200.0), Meters(7_600.0)),
        radius: (Meters(10.0), Meters(30.0)),
        y_spread: Meters(1_100.0),
    };

    ScenarioConfig {
        description: "A planetoid, its debris ring, and a ship flying the ORBIT verb around it."
            .to_string(),
        events: vec![
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                // The photo rig, authored content rather than an example-side
                // observer swap: scale 1.0 around the origin reproduces the kit's
                // exact key/rim/fill numbers, so the captured frames are unchanged.
                actions: [
                    vec![
                        planetoid(),
                        debris.action(game_assets),
                        player,
                        beacon(),
                        EventActionConfig::VariableSet(VariableSetActionConfig {
                            key: "orbit_stable".to_string(),
                            expression: VariableExpressionNode::new_term(
                                VariableTermNode::new_factor(VariableFactorNode::new_literal(
                                    VariableLiteral::Number(0.0),
                                )),
                            ),
                        }),
                    ],
                    ThreePointRig::around("photo", Meters3::ZERO, 1.0).actions(),
                ]
                .concat(),
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnOrbitStable,
                once: None,
                filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some(PLANETOID_ID.to_string()),
                    other_id: Some(PLAYER_ID.to_string()),
                    ..default()
                })],
                actions: vec![EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "orbit_stable".to_string(),
                    expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                })],
            },
        ],
        ..ScenarioConfig::new(
            "the_ring".to_string(),
            "The Ring".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The planetoid: the set's subject and the well the whole scene is about.
///
/// A PLANET, and an ICE one. Two separate reasons:
/// - A world, not a rock, because at this size the difference is the whole
///   picture: a scaled-up asteroid is a lump of noise with a rock texture
///   tiled across it, while a planet draws banded terrain at a size that does
///   not scale with the body. A shot of the flight computer holding a ring
///   needs something under the ring that reads as somewhere.
/// - Ice, because every figure this set ships is a picture of a cyan holo
///   construct - the orbit ring, the radius spoke, the burn ribbon - drawn
///   ACROSS the body, and against grey stone the two read as one grey mass
///   with lines on it. An ice world is pale and blue-shifted, so the construct
///   has a surface to sit on and the body has a silhouette. The debris ring
///   stays stone, which is what gives the pair its contrast.
pub fn planetoid() -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLANETOID_ID.to_string(),
            name: "Planetoid".to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Planet(PlanetConfig::new(
            PlanetType::IceWorld,
            PLANETOID_RADIUS,
            PLANETOID_SEED,
            PLANETOID_MASS,
        )),
    })
}

/// The survey beacon: the departure leg's destination, and the only thing in
/// the set the player is given a reason to fly to.
pub fn beacon() -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: BEACON_ID.to_string(),
            name: "Survey Beacon".to_string(),
            position: BEACON_POSITION,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: "SURVEY".to_string(),
            // Bigger than a nav point needs to be: the arrival frame is a
            // picture of the thing at the end of the leg, and a 30 m orb at
            // the far end of a standoff is a pixel.
            radius: Meters(60.0),
            color: Color::srgb(0.4, 0.75, 1.0),
            // No trigger area: nothing in this set springs on arrival.
            area_radius: None,
            lock_signature: Some(BEACON_SIGNATURE),
        }),
    })
}

/// One posed ship in the set, in the bare hull look.
pub fn ship(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    controller: SpaceshipController,
    allegiance: Option<Allegiance>,
    hull: ShipDesign,
) -> EventActionConfig {
    styled_ship(
        id,
        name,
        position,
        rotation,
        controller,
        allegiance,
        hull,
        ShipLook::default(),
    )
}

/// One posed ship in the set, wearing `look`.
fn styled_ship(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    controller: SpaceshipController,
    allegiance: Option<Allegiance>,
    hull: ShipDesign,
    look: ShipLook,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller,
            allegiance,
            design: ShipDesignSource::Inline(hull),
            look,
            ..default()
        }),
    })
}

/// Put the HUD on (the contextual rules decide what is actually in shot) and
/// take the fps/version status bar back out.
///
/// The bar is not part of the instrument set a shot is showing: its version
/// item names the commit the debug build came from, so every re-shoot bakes a
/// different hash into the image, and its fps item puts the capture rig's
/// cadence on the page. Dropped here rather than at each call site, so a
/// producer cannot ship the bar by forgetting a line.
#[cfg(feature = "debug")]
pub fn hud_instrument(world: &mut World) {
    if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
        *hud = HudVisibility::On;
    }
    hide_status_bar(world);
}

/// Clean the screen, for the beats whose camera has left the player's ship.
#[cfg(feature = "debug")]
pub fn hud_cinematic(world: &mut World) {
    if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
        *hud = HudVisibility::Cinematic;
    }
}

/// Pin the camera for a framing the follow camera does not give.
#[cfg(feature = "debug")]
pub fn pose(world: &mut World, position: Meters3, look_at: Meters3) {
    pose_camera(world, position, look_at);
}

/// Pin a STILL framing: the pose, plus stopping any leg camera that would
/// otherwise re-solve it out from under this one on the next frame.
#[cfg(feature = "debug")]
pub fn pin(world: &mut World, position: Meters3, look_at: Meters3) {
    world.remove_resource::<LegCamera>();
    pose(world, position, look_at);
}

/// Where the photo rig's key light comes FROM (`shared/kit.rs`). A DIRECTION,
/// not a distance - the rig is direction-only, so which half of a hull is lit
/// depends on the hull's ATTITUDE, and a maneuvering ship changes attitude for
/// a living.
#[cfg(feature = "debug")]
pub const KEY_FROM: Vec3 = Vec3::new(-6.0, 5.0, 6.0);

/// A camera offset perpendicular to `track` that keeps the lens on the key
/// light's side of the subject: [`KEY_FROM`] with its along-track component
/// removed. Every leg framing offsets along this rather than along a world axis,
/// which is the difference between a hull with shape on it and the flat dark
/// silhouette an arbitrary side gives once the ship has swung around.
#[cfg(feature = "debug")]
pub fn lit_side(track: Vec3) -> Vec3 {
    let key = KEY_FROM.normalize();
    (key - track * key.dot(track))
        .try_normalize()
        .unwrap_or(Vec3::Y)
}

/// A camera that FLIES with the ship: the offsets are in the ship's own frame
/// (`side` along [`lit_side`], `along` down its track, `up` in world Y) and
/// [`drive_leg_camera`] re-solves them every frame while this is present.
///
/// A leg camera CANNOT be a single pinned pose. The ship crosses the transfer at
/// 650 m/s, so the ~0.3 s a framing beat holds is 200 m of travel - the first
/// cut of the flip beat pinned its camera 220 m ahead of the ship and the ship
/// flew straight through it, leaving an empty frame.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Copy)]
pub struct LegCamera {
    /// Offset onto the key light's side of the hull.
    pub side: Meters,
    /// Offset down the track: negative is behind the ship, positive ahead.
    pub along: Meters,
    /// Offset in world Y.
    pub up: Meters,
    /// How far up the track the lens aims past the ship. Positive drops the hull
    /// low in the frame and gives the space it is flying into to the shot.
    pub look_ahead: Meters,
}

/// The filtered world-space pose of a moving leg camera.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Copy)]
struct LegCameraTrack {
    position: Meters3,
    look_at: Meters3,
}

/// Re-solve the leg camera against the ship's live position and track.
#[cfg(feature = "debug")]
fn drive_leg_camera(world: &mut World) {
    let Some(rig) = world.get_resource::<LegCamera>().copied() else {
        world.remove_resource::<LegCameraTrack>();
        return;
    };
    let ship = ship_position(world);
    let heading = ship_heading(world);
    let offset =
        lit_side(heading) * rig.side.get() + heading * rig.along.get() + Vec3::Y * rig.up.get();
    let desired_position = ship + Meters3(offset);
    let desired_look_at = ship + Meters3(heading * rig.look_ahead.get());
    let delta = world.resource::<Time>().delta_secs().min(0.1);
    let alpha = 1.0 - (-10.0 * delta).exp();
    let mut track = world
        .remove_resource::<LegCameraTrack>()
        .unwrap_or(LegCameraTrack {
            position: desired_position,
            look_at: desired_look_at,
        });
    track.position = Meters3(track.position.get().lerp(desired_position.get(), alpha));
    track.look_at = Meters3(track.look_at.get().lerp(desired_look_at.get(), alpha));
    pose(world, track.position, track.look_at);
    world.insert_resource(track);
}

/// Solve from the current render pose before the override and propagation.
#[cfg(feature = "debug")]
pub fn install_leg_camera(app: &mut App) {
    app.add_systems(
        PostUpdate,
        drive_leg_camera.in_set(CameraAuthoritySystems::Solve),
    );
}

/// Install a leg camera on a bearing of your own, and CUT to it: the filtered
/// pose is dropped, so the rig starts solved at the new offset instead of
/// sliding there over the next second.
///
/// [`chase`] and [`lead`] are the two bearings worth naming; this is what a
/// montage of several needs.
#[cfg(feature = "debug")]
pub fn leg(world: &mut World, side: Meters, along: Meters, up: Meters, look_ahead: Meters) {
    world.remove_resource::<LegCameraTrack>();
    world.insert_resource(LegCamera {
        side,
        along,
        up,
        look_ahead,
    });
}

/// Fly the camera behind the ship on the key side. The framing for a ship under
/// power, since the drive is at the back and so is the lens.
#[cfg(feature = "debug")]
pub fn chase(world: &mut World, side: Meters, back: Meters, up: Meters, look_ahead: Meters) {
    leg(world, side, -back, up, look_ahead);
}

/// Fly the camera ahead of the ship on the key side. The framing for a ship
/// under RETRO power: braking, the drive fires down the track, so the lens has
/// to be down the track with it.
#[cfg(feature = "debug")]
pub fn lead(world: &mut World, side: Meters, ahead: Meters, up: Meters) {
    leg(world, side, ahead, up, Meters::ZERO);
}

/// Engage the ORBIT verb on the planetoid's well with an explicit plan - the
/// same [`Autopilot`] component the keybind inserts, so the ring the ship flies
/// is the flight computer's and not an animation.
///
/// The plan is explicit rather than left to the verb because the ring is the
/// SET's geometry: an unplanned engage circularizes at whatever radius the ship
/// happens to be at, and every camera here is measured off [`ORBIT_RADIUS`].
#[cfg(feature = "debug")]
pub fn engage_orbit(world: &mut World) {
    let well = world
        .query_filtered::<Entity, With<GravityWell>>()
        .iter(world)
        .next();
    let (Some(well), Some(player)) = (well, player_root(world)) else {
        warn!("flight: no well or player to engage ORBIT on");
        return;
    };
    // The derived body radius, logged because it is the number this whole set
    // is sized off and it is NOT the authored one: the noise displaces the mesh
    // outward by a seeded factor, so a run that drifts far from the sizing note
    // above shows it here rather than in a frame full of rock.
    let body_radius = world.get::<GravityWell>(well).map(|well| well.body_radius);
    world
        .entity_mut(player)
        .insert(Autopilot::engage(AutopilotAction::Orbit {
            well,
            // `OrbitPlan` is flight state, so the ring crosses to world units
            // here.
            plan: Some(OrbitPlan {
                radius: ORBIT_RADIUS.to_engine(),
                normal: ORBIT_NORMAL,
            }),
        }));
    info!(
        "flight: ORBIT engaged at r = {} m on a body of radius {:?} world units",
        ORBIT_RADIUS.get(),
        body_radius
    );
}

/// Hand the camera back to the game: stop flying any leg rig, then drop the
/// pinned pose.
#[cfg(feature = "debug")]
pub fn unpose(world: &mut World) {
    world.remove_resource::<LegCamera>();
    let camera = {
        let mut query = world.query_filtered::<Entity, With<ScenarioCameraMarker>>();
        query.iter(world).next()
    };
    if let Some(camera) = camera {
        world.entity_mut(camera).remove::<ScriptedCameraPose>();
    }
}

/// Engage the travel computer on the survey beacon - the same [`Autopilot`] the
/// G keybind inserts. Engaging it straight over a held orbit replaces the
/// component, which is what a pilot changing verbs does.
#[cfg(feature = "debug")]
pub fn engage_goto(world: &mut World) {
    let (Some(player), Some(beacon)) = (player_root(world), entity_by_id(world, BEACON_ID)) else {
        warn!("flight: no player or beacon to engage the travel computer on");
        return;
    };
    world
        .entity_mut(player)
        .insert(Autopilot::engage(AutopilotAction::Goto { target: beacon }));
    info!("flight: GOTO engaged on the survey beacon");
}

/// The first entity carrying scenario id `id`.
#[cfg(feature = "debug")]
pub fn entity_by_id(world: &mut World, id: &str) -> Option<Entity> {
    let mut query = world.query::<(Entity, &EntityId)>();
    query
        .iter(world)
        .find(|(_, live)| live.0 == id)
        .map(|(entity, _)| entity)
}

/// Advance once the leg is actually under way: the computer has published its
/// numbers and the ship is closing on the destination.
#[cfg(feature = "debug")]
pub fn player_burning() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        maneuver(world).is_some_and(|telemetry| telemetry.closing_speed > 20.0)
    })
}

/// Advance the frame the flip starts - approximately. The predicate keys on a
/// missing flip point plus a live closing speed, and a missing flip point is
/// not the same fact as a brake: a leg also publishes none below the
/// coast-estimate floor, under a well pull with no stopping plan, and inside a
/// GOTO standoff (`ManeuverTelemetry::braking` is the honest flag). The speed
/// gate is what makes this read as a brake on the long deep-space legs the
/// shipped scripts fly; a leg engaged already fast and already close would
/// satisfy it before the hull has turned.
#[cfg(feature = "debug")]
pub fn player_braking() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        maneuver(world).is_some_and(|telemetry| {
            telemetry.flip_point.is_none() && telemetry.closing_speed > 5.0
        })
    })
}

/// Advance once the flip has finished and the retro burn is lit: no flip point
/// published, and past the align phase the swing spends its time in. The phase
/// gate is what carries this one - there is no speed gate, so the missing flip
/// point alone would also match the three non-braking states
/// `player_braking` lists.
#[cfg(feature = "debug")]
pub fn player_retro_burning() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        let braking = maneuver(world).is_some_and(|telemetry| telemetry.flip_point.is_none());
        braking && autopilot_phase(world) == Some(AutopilotPhase::Burn)
    })
}

/// Advance once the leg is essentially over: inside the arrival standoff
/// (`FlightSettings::arrival_standoff` is 50 world units, so 500 m, and the
/// telemetry's distance is to the target SURFACE), with the closing speed off
/// the top of the brake.
///
/// The thresholds below are ENGINE figures: `ManeuverTelemetry` still publishes
/// world units and world units per second.
#[cfg(feature = "debug")]
pub fn player_arrived() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        maneuver(world)
            .is_some_and(|telemetry| telemetry.distance < 80.0 && telemetry.closing_speed < 60.0)
    })
}

/// The live numbers of the player's engaged leg, if there is one.
#[cfg(feature = "debug")]
pub fn maneuver(world: &World) -> Option<&ManeuverTelemetry> {
    world.get::<ManeuverTelemetry>(player_root_ref(world)?)
}

/// Advance once the insertion burn is actually lit.
#[cfg(feature = "debug")]
pub fn orbit_burning() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| autopilot_phase(world) == Some(AutopilotPhase::Burn))
}

/// Advance once the ship is circularized: ORBIT reports `Hold` when the velocity
/// error is inside the hold tolerance (`flight/autopilot.rs`), which is the
/// engine's own definition of "on the ring" and better than any settling time
/// this file could guess.
#[cfg(feature = "debug")]
pub fn orbit_holding() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| autopilot_phase(world) == Some(AutopilotPhase::Hold))
}

/// The phase of the player's engaged maneuver, if there is one.
#[cfg(feature = "debug")]
pub fn autopilot_phase(world: &World) -> Option<AutopilotPhase> {
    Some(world.get::<Autopilot>(player_root_ref(world)?)?.phase)
}

/// The ship root's current eased position, or its spawn point if it is gone.
#[cfg(feature = "debug")]
pub fn ship_position(world: &mut World) -> Meters3 {
    player_root(world)
        .and_then(|player| world.get::<Transform>(player))
        .map(|transform| Meters3::from_engine(transform.translation))
        .unwrap_or_else(start_position)
}

/// Below this speed the ship has no track and the hull answers instead.
///
/// A ship that has arrived is not a ship at rest: it holds a few meters a
/// second of residual drift, in whatever direction the last of the brake left
/// it. `try_normalize` is happy to hand that back as a unit vector, and a leg
/// camera then hangs its whole bearing on it - which is how the arrival loop
/// came to end on two seconds of a drive bell pointed at the lens. Ten meters
/// a second is an order of magnitude under the slowest deliberate manoeuvre
/// in this set and two orders under a transfer, so nothing under way can
/// reach it.
#[cfg(feature = "debug")]
const TRACK_SPEED_FLOOR: Meters = Meters(10.0);

/// The direction the ship is travelling: its velocity, because on a ring the
/// track and the nose are not the same thing (the hull leads its own turn), and
/// the chase camera is a camera on the TRACK. Falls back to the hull's forward
/// below [`TRACK_SPEED_FLOOR`], which covers both a ship still at rest and one
/// that has arrived and is only drifting.
#[cfg(feature = "debug")]
pub fn ship_heading(world: &mut World) -> Vec3 {
    let Some(player) = player_root(world) else {
        return Vec3::NEG_Z;
    };
    // Engine boundary: `LinearVelocity` is avian's, in world units per second,
    // and the floor is authored in meters.
    let velocity = world
        .get::<avian3d::prelude::LinearVelocity>(player)
        .map(|velocity| velocity.0)
        .unwrap_or(Vec3::ZERO);
    let track = (velocity.length() >= TRACK_SPEED_FLOOR.to_engine())
        .then(|| velocity.try_normalize())
        .flatten();
    track.unwrap_or_else(|| {
        world
            .get::<Transform>(player)
            .map(|transform| transform.forward().as_vec3())
            .unwrap_or(Vec3::NEG_Z)
    })
}

/// The player's ship root.
#[cfg(feature = "debug")]
pub fn player_root(world: &mut World) -> Option<Entity> {
    let mut query =
        world.query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>();
    query.iter(world).next()
}

/// The player's ship root, from a read-only world (what a predicate gets).
#[cfg(feature = "debug")]
pub fn player_root_ref(world: &World) -> Option<Entity> {
    world
        .try_query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()?
        .iter(world)
        .next()
}
