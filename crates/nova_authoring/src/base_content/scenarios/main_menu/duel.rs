//! The duel-cycle main-menu backdrop. Two AI ships fight inside a bounded
//! arena. The surviving ship becomes the target of a scripted torpedo, then
//! the scenario resets.
//!
//! The silhouettes stay distinct at menu scale: the interceptor is a symmetric
//! arrowhead; the raider is a hammerhead with one offset outrigger drive. Each
//! carries two PDC mounts.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::{
    prelude::*,
    variables::{
        VariableConditionNode, VariableExpressionNode, VariableFactorNode, VariableTermNode,
    },
};
use nova_ship::prelude::*;

use super::shared::{backdrop_camera, backdrop_rig, planetoid_glow};
use crate::{
    base_content::{assets::BaseContentAssets, items::PDC_ROUND, scenarios::SCATTER_SEED, ships},
    scenario_helpers::{entity, entity_pair, number, number_equals, set_number},
};

/// The finisher battery's park: far outside the ~+-2.3 km camera frame AND
/// beyond the winner's leash + turret reach (2.5 km + 2 km) of the arena
/// center, so a victor lunging off a blast hit can never bring its guns onto
/// the battery before the leash walks it home. With the launch SCRIPTED there
/// is no AI envelope to stay inside of.
const BATTERY_POS: Meters3 = Meters3::new(-9_500.0, 0.0, 0.0);
/// Off-screen entrances, one per side, with a little vertical split so the
/// approach lines cross instead of meeting head-on.
///
/// The victor flies the LOWER line, here and on its patrol. Both hulls carry
/// their PDC mounts on the dorsal face only and a mount depresses 10 degrees
/// at most, so inside about 1 km the lower ship's guns bear and the upper
/// ship's are masked by its own hull. With the split the other way the victor
/// is silent through the whole merge while the rival shoots it.
///
/// Both tracks sit 150 m left of the arena center. The ships cross right of
/// their loops' middle, and that offset puts the crossing in the gap between
/// the menu's panels instead of at the edge of the right one.
const VICTOR_SPAWN: Meters3 = Meters3::new(-4_350.0, 50.0, 1_000.0);
const RIVAL_SPAWN: Meters3 = Meters3::new(4_050.0, 450.0, -1_000.0);
/// Mirrored center loops, shared by each ship's passive routine and its
/// scenario helm order. The order owns translation during combat while the AI
/// keeps acquiring, aiming and firing, so target-relative combat motion cannot
/// carry the pair out of the camera shot.
const VICTOR_PATROL: [Meters3; 3] = [
    Meters3::new(-850.0, 150.0, 500.0),
    Meters3::new(550.0, 100.0, -500.0),
    Meters3::new(-150.0, 50.0, 700.0),
];
const RIVAL_PATROL: [Meters3; 3] = [
    Meters3::new(550.0, 300.0, -500.0),
    Meters3::new(-850.0, 350.0, 500.0),
    Meters3::new(-150.0, 250.0, -700.0),
];
const VICTOR_PATROL_ORDER: &str = "duel_victor_patrol";
const RIVAL_PATROL_ORDER: &str = "duel_rival_patrol";

/// The backdrop camera, aimed at the arena center.
const CAMERA_POS: Meters3 = Meters3::new(0.0, 570.0, 1_920.0);
/// Where the victor waits for the siege torpedo, whenever the rival fell.
///
/// The menu covers the right 30% of the frame and can cover the left 45%
/// below mid height. Seen from [`CAMERA_POS`] through the default 45 degree
/// vertical field of view, this mark sits just right of center and about a
/// third of the way down at any aspect from 4:3 to 16:9: above the left
/// panels, left of the right one. The torpedo flies in from the battery at
/// this height, so its last 1.1 km at 4:3 and 1.5 km at 16:9 cross the upper
/// left of the frame.
const FINALE_MARK: Meters3 = Meters3::new(50.0, 300.0, 0.0);
/// The victor's two finale orders: fly to the mark, then hold it.
const VICTOR_HOLD_ORDER: &str = "duel_victor_hold";
const VICTOR_FACE_ORDER: &str = "duel_victor_face";

/// The two duelists, by the ids every spawn, order, filter and forfeit names.
const VICTOR_ID: &str = "duel_victor";
const RIVAL_ID: &str = "duel_rival";
/// The off-screen battery, and the scatter prefix its arena dressing takes.
const FINISHER_ID: &str = "duel_finisher";
const ROCK_ID_PREFIX: &str = "duel_rock_";
/// The act's timer keys: the finisher clock, the aftermath drift, the spawn
/// batch's flush, and the stall watchdog.
const TIMER_FINISHER_BEAT: &str = "duel_finisher_beat";
const TIMER_RESET: &str = "duel_reset";
const TIMER_RESPAWN: &str = "duel_respawn";
const TIMER_WATCHDOG: &str = "duel_watchdog";

/// The out-of-bounds fail-safe, centered on the ordered fight. The patrol
/// orders keep ordinary combat inside the shot; this shell still resolves an
/// act if a collision, blast or crippled drive throws one actor clear.
const ARENA_ID: &str = "duel_arena";
const ARENA_RADIUS: Meters = Meters(1_800.0);
/// The act is decided ONCE - by a defeat or by a forfeit, whichever lands
/// first. Without the latch a neutralized wreck coasting out of the arena
/// would re-arm the finisher clock mid-flight and put a second siege torpedo
/// in the air, the doubling the 20 s re-arm exists to prevent.
const VAR_DECIDED: &str = "duel_decided";

/// The finisher battery's only section, named so the scripted launch can reach
/// it by id.
const FINISHER_BAY: &str = "siege_bay";

/// The Breaker bay's tube, in build cells: one cell square, two deep.
const BAY_CELLS: Vec3 = Vec3::new(1.0, 1.0, 2.0);

/// Scenario-local bay used only by the scripted menu cycle.
///
/// Its values exceed supported player-buildable content, so the section stays
/// inline instead of appearing in the editor catalog.
///
/// `blast_damage` 6000 over a 450 m radius kills the victor from any side in
/// one hit: pressure keeps 65% through each plate it destroys, so the eighth
/// layer still takes about 265 (over a 200 plate) and the fifth about 960
/// (over the 500 bridge). The interceptor is eight cells long; its bridge is
/// the fifth cell of the upper deck from the stern and nothing covers it from
/// the bow or either side.
/// `projectile_health` 50000 exceeds the damage four PDC mounts can deal during
/// the approximately 6 s closing window, so the round remains visible under
/// fire and still reaches the target.
fn siege_bay(assets: &BaseContentAssets) -> SectionConfig {
    SectionConfig {
        base: BaseSectionConfig {
            id: FINISHER_BAY.to_string(),
            damage_effects: DamageEffects(vec![DamageEffect::Cracks, DamageEffect::Sparks]),
            name: "Siege Torpedo Bay Section".to_string(),
            description: "A capital-grade siege torpedo battery: slow salvo, \
                          armored ordnance, ship-killing blast."
                .to_string(),
            health: 100.0,
            density: 1.0,

            strip_yield: None,
            strip_keep: None,
            destroy_sound: Some(assets.section_destroy_sound.clone()),
            collider: Some(SectionCollider::Cuboid { size: BAY_CELLS }),
            link_points: bay_link_points(),
            // Nothing mounts this but the battery, and the battery is not a
            // hull anybody edits.
            hide_in_editor: true,
            animations: bay_muzzle_door(),
        },
        kind: SectionKind::Torpedo(TorpedoSectionConfig {
            ammo: "base/Torpedo".into(),
            render_mesh: Some(assets.torpedo_bay.clone()),
            render_mesh_transform: None,
            projectile_render_mesh: None,
            // The muzzle point on the door plane, and the birth centred one
            // cell back inside the tube, so the round slides out through the
            // open iris.
            spawn_offset: Vec3::NEG_Z * BAY_CELLS.z * 0.5,
            // The launch axis is the spawner's +Y; this turns it onto the
            // section's -Z, the one face `bay_link_points` leaves unlinkable
            // so it can be a muzzle. Without it the tube ejects through its
            // own roof.
            spawn_rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            spawn_recess: BAY_CELLS.z * 0.5,
            fire_rate: 1.0,
            spawner_speed: MetersPerSecond(80.0),
            // Long enough to cross the arena, short enough that a round whose
            // target died mid-flight cleans itself up.
            projectile_lifetime: 60.0,
            arm_time: 0.5,
            arm_distance: Meters(50.0),
            // Dropped, then lit: the bay ejects on a cold charge and the motor
            // catches once the round is clear.
            ignition_delay: 0.6,
            nav_constant: 4.0,
            linear_damping: 0.4,
            blast_radius: Meters(450.0),
            blast_damage: 6000.0,
            blast_effect: None,
            launch_effect: None,
            launch_sound: Some(assets.torpedo_launch_sound.clone()),
            door_sound: Some(assets.torpedo_door_sound.clone()),
            detonation_sound: Some(assets.torpedo_detonation_sound.clone()),
            dud_sound: Some(assets.torpedo_dud_sound.clone()),
            intercept_sound: Some(assets.torpedo_intercept_sound.clone()),
            ignition_sound: Some(assets.torpedo_ignition_sound.clone()),
            reload_sound: Some(assets.torpedo_rack_sound.clone()),
            projectile_health: 50000.0,
            torpedo_type: breaker(),
            ammunition: AmmoCapacity::Limited(6),
            reload: ReloadConfig::Batch(SectionReloadConfig {
                delay: 10.0,
                amount: 1,
            }),
        }),
    }
}

/// **Breaker** - the capital siege warhead this act ends on.
///
/// Half the Serpent's weave amplitude at twice the cruise, so the flight path
/// swings about as wide (the swing scales with both) and the round reads as a
/// committed run rather than a dance. It needs the evasion least: its armour
/// already beats point defense outright.
fn breaker() -> TorpedoTypeConfig {
    TorpedoTypeConfig {
        name: "Breaker".to_string(),
        // Deep crimson, so it reads apart from the duelists' own ordnance.
        tint: Color::srgb(0.75, 0.1, 0.12),
        // The closing window through a point-defense envelope is what makes a
        // siege round hard to stop.
        max_speed: MetersPerSecond(700.0),
        weave_angle: 0.22,
        weave_rate: 1.4,
    }
}

/// The bay's sockets: the breech plate, and one per cell on each flank.
///
/// The muzzle face (-Z) carries NONE: a socket there is an invitation to bolt
/// a plate over the iris the round leaves through.
fn bay_link_points() -> Vec<LinkPoint> {
    let mut points = vec![LinkPoint {
        id: "positive_z".to_string(),
        position: Vec3::Z * (BAY_CELLS.z * 0.5),
        normal: Vec3::Z,
    }];
    for (face, normal) in [
        ("positive_x", Vec3::X),
        ("negative_x", Vec3::NEG_X),
        ("positive_y", Vec3::Y),
        ("negative_y", Vec3::NEG_Y),
    ] {
        for (cell, z) in [("fore", -0.5), ("aft", 0.5)] {
            points.push(LinkPoint {
                id: format!("{face}_{cell}"),
                position: normal * 0.5 + Vec3::Z * z,
                normal,
            });
        }
    }
    points
}

/// The iris over the tube mouth, opened on the launch cue and shut after it.
fn bay_muzzle_door() -> Vec<SectionAnimation> {
    vec![SectionAnimation {
        cue: SectionAnimationCue::MuzzleDoor,
        node_prefix: "door_petal_".to_string(),
        // Past vertical, so the open petals read as a flared crown around the
        // dark throat rather than six posts.
        motion: SectionAnimationMotion::RotateX { degrees: 105.0 },
        open_seconds: 0.25,
        close_seconds: 0.7,
    }]
}

/// What a duelist's bridge is built to take, so the act runs its length.
const DUELIST_BRIDGE_HEALTH: f32 = 500.0;

/// The rival comes apart once it has lost a fifth of its built health, so the
/// act's first half ends on the first good pass instead of a long chase of a
/// hull at half health.
const RIVAL_COLLAPSE_THRESHOLD: f32 = 0.8;
/// What each side's guns hit for; the catalog PDC round is 4.
///
/// The rival is 2960 health of 60-health plates, so a fifth of it is 592. Two
/// mounts put 200 rounds a second on it from 1.8 km: a round of 8 takes the
/// fifth in half a second and the fight is over before the ships meet. At 1
/// the first pass broke only two plates and the rival fell on the second
/// pass, 27 s after the first hit. At 4 the rival fell within a second of the
/// first hit, still at the frame's top edge behind the menu title. This value
/// takes the fifth on the first pass after about 3 s of fire, once the rival
/// has come out into the open frame, where it breaks up in view.
const VICTOR_PDC_DAMAGE: f32 = 2.0;
/// Low enough that the rounds the rival lands before its own hull masks its
/// guns cannot break a 60-health plate. Both of the victor's mounts stand on
/// one outboard plate each, and a victor with no gun is neutralized: the
/// finisher needs a whole, armed ship to kill.
const RIVAL_PDC_DAMAGE: f32 = 0.25;
/// The victor's magazine per mount. The catalog 500 holds 100 back for point
/// defense, so a mount fires 4 s at a ship and then reloads for 3 s: the
/// opening burst from 1.8 km would leave the victor dry at the merge.
const VICTOR_PDC_MAGAZINE: u32 = 1_000;

/// A spawn patch for one PDC mount: its per-hit damage, and its magazine
/// where the duel changes it.
fn turret_patch(
    bullet_damage: f32,
    ammunition: Option<AmmoCapacity>,
) -> SpaceshipSectionConfigPatch {
    SpaceshipSectionConfigPatch {
        config: SectionConfigPatch {
            kind: Some(SectionKindPatch::Turret(TurretSectionConfigPatch {
                bullet_damage: Some(bullet_damage),
                ammunition,
                ..Default::default()
            })),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Every named mount on a design, retuned to the duel's numbers.
fn retuned(
    design: ShipDesignSource,
    patches: impl IntoIterator<Item = (&'static str, SpaceshipSectionConfigPatch)>,
) -> ShipDesignSource {
    patches
        .into_iter()
        .fold(design, |design, (section, patch)| {
            ships::patched_section(design, section, patch)
        })
}

/// One duelist: the shipped `hull`, in its own look, that flies in from
/// off-screen onto an in-frame patrol triangle. The arrival grace keeps its
/// guns quiet on the entrance;
/// the scenario patrol order owns its helm before and during combat. The AI
/// still acquires, aims and fires under an order, but cannot replace the
/// centered route with target-relative combat motion.
fn duelist(
    id: &str,
    name: &str,
    spawn: Meters3,
    patrol: [Meters3; 3],
    hull: &str,
    design: ShipDesignSource,
    allegiance: Option<Allegiance>,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position: spawn,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance,
            controller: SpaceshipController::AI(AIControllerConfig {
                patrol: patrol.to_vec(),
                // The leash anchors on the same center route as a fallback if
                // an order ends or fails.
                leash: Some(Meters(2_500.0)),
                engage_delay: Some(6.0),
                // Ordered patrols use the ship's arrival standoff, not the AI
                // route's waypoint slack. Press close to each mark so the
                // triangles do not shrink by the default 500 m at each corner.
                arrival_standoff: Some(Meters(100.0)),
                ..Default::default()
            }),
            // Hardened bridges on BOTH duelists: the tight rings make the
            // merge a nose-to-nose joust, and a stock controller dies to the
            // opening burst - which under the brain-death defeat rule would
            // end the act seconds after it starts. The 500 keeps the DOGFIGHT
            // on screen; however the loser finally cripples (guns, computer,
            // or full destruction), the defeat chain fires and the finale
            // plays. No plate stands in for the 500: the interceptor bridge
            // is open on four faces (top, bow, both sides) and the raider
            // bridge on its keel face.
            design: ships::patched_section(
                design,
                ships::BLOCK_BRIDGE_SECTION_ID,
                ships::section_health(DUELIST_BRIDGE_HEALTH),
            ),
            look: ships::look(hull),
            lootable: false,
            // Equal reserves keep the duel even: each magazine refills from
            // its own hold, and a dry duelist fights on with what is loaded.
            inventory: ShipInventoryStock::new([(PDC_ROUND.into(), 2_000)]),
            credits: 2_000,
            ..Default::default()
        }),
    }
}

/// One loop of a duelist's scenario-owned center route. `PatrolShip` completes
/// after a lap, and its completion handler issues this same order again.
fn ordered_patrol(order: &str, ship: &str, waypoints: [Meters3; 3]) -> EventActionConfig {
    EventActionConfig::PatrolShip(PatrolShipActionConfig {
        order: order.to_string(),
        ship: ship.to_string(),
        waypoints: waypoints.to_vec(),
    })
}

/// A repeating menu combat cycle. Two ships enter from opposite sides. A ship
/// outside the arena is removed so the remaining AI does not chase it beyond
/// the camera frame. After one ship remains, a scripted bay fires at intervals
/// until the target is destroyed. The scenario switch then clears all spawned
/// ships, debris, and ordnance before the next backdrop.
pub(crate) fn menu_duel(assets: &BaseContentAssets) -> ScenarioConfig {
    let cubemap = assets.cubemap.clone();
    let asteroid_texture = assets.asteroid_texture.clone();
    let mut stage = Vec::new();

    // An OPEN arena: no planetoid - chase lines pin against a central rock
    // and its SOI drags the fight onto it - just a
    // sparse dressing ring well below the fight plane. A crippled loser
    // drifting into the rocks is harmless now - brain-death neutralizes it
    // the moment its computer (or last gun) goes, rocks or no rocks.
    stage.extend(backdrop_rig("duel").objects());
    stage.push(planetoid_glow("duel_lamp"));

    // One scripted siege bay with no controller. The launch action does not
    // need AI or detection range. It
    // sits NEUTRAL until the beat flips it Enemy: an Enemy battery would be
    // a live acquisition target, and the freshly-victorious ship - still in
    // its combat hold, which keeps ANY acquired hostile - would break off
    // its victory lap and drift toward the frame's left edge chasing it
    // (the observed end-of-duel drift). Neutral is invisible to
    // acquisition; the flip lands only for the kill window, when the
    // ordnance must inherit Enemy so the victor's PD engages (and loses).
    stage.push(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: FINISHER_ID.to_string(),
            name: "Duel Finisher".to_string(),
            position: BATTERY_POS,
            rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: Some(Allegiance::Neutral),
            controller: SpaceshipController::None,
            design: ships::inline_design(vec![SpaceshipSectionConfig {
                id: FINISHER_BAY.to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: SectionSource::Inline(siege_bay(assets)),
            }]),
            lootable: false,
            inventory: ShipInventoryStock::new([]),
            credits: 2_000,
            ..Default::default()
        }),
    });

    // Sparse dressing ring, below the fight plane: without it the arena has
    // no depth parallax.
    let rock_scatter = EventActionConfig::ScatterObjects(ScatterObjectsConfig {
        id_prefix: ROCK_ID_PREFIX.to_string(),
        count: 12,
        seed: SCATTER_SEED ^ 0x5,
        region: ScatterRegion::Ring {
            center: Meters3::ZERO,
            inner: Meters(1_500.0),
            outer: Meters(2_200.0),
            y_min: Meters(-700.0),
            y_max: Meters(-350.0),
        },
        template: ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: ROCK_ID_PREFIX.to_string(),
                name: "Duel Rock".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: Some(AssetRef::from("self://sounds/destroy_rock.wav")),
                radius: Meters(10.0),
                texture: asteroid_texture,
                // This backdrop is deliberately an OPEN arena with no
                // planetoid (see `menu_duel`): an intentional stationary
                // start, not a well interaction.
                initial_velocity: MetersPerSecond3::ZERO,
                seed: None,
                lock_signature: None,
            }),
        },
        asteroid_radius: Some((Meters(10.0), Meters(30.0))),
        // Scenery, and it has to stay scenery: this ring sits far below a
        // gunfight that owns the frame's light. Stone and dark carbon only -
        // carbon reads as depth without competing with a muzzle flash, and a
        // glossy ice body down there would pull the eye off the duel.
        asteroid_designs: vec![
            ("base/rock".into(), KIND_ROCK.into(), 7),
            ("base/carbon".into(), KIND_CARBON.into(), 3),
        ],
        min_separation: None,
    });

    let victor_mount = turret_patch(
        VICTOR_PDC_DAMAGE,
        Some(AmmoCapacity::Limited(VICTOR_PDC_MAGAZINE)),
    );
    let rival_mount = turret_patch(RIVAL_PDC_DAMAGE, None);

    // The victor's TIGHT center loop is both its fallback routine and its
    // ordered route. The order keeps the live fight mid-shot; the finale has
    // its own mark.
    let spawn_victor = EventActionConfig::SpawnScenarioObject(duelist(
        VICTOR_ID,
        "Duel Victor",
        VICTOR_SPAWN,
        VICTOR_PATROL,
        ships::INTERCEPTOR_SHIP_ID,
        retuned(
            ShipDesignSource::prototype(ships::INTERCEPTOR_SHIP_ID),
            [
                ("pdc_port", victor_mount.clone()),
                ("pdc_starboard", victor_mount),
            ],
        ),
        // The relation model only makes Player<->Enemy hostile: one duelist
        // must fly the player's colors for AI-vs-AI combat to exist. It also
        // makes the Enemy finisher's ordnance hostile to the winner.
        Some(Allegiance::Player),
    ));
    // The rival's ring mirrors the victor's tight center ring, so the
    // fight's whole geometry - approach, merge, chase - happens in the
    // middle of the frame instead of wandering to the edges.
    let spawn_rival = EventActionConfig::SpawnScenarioObject(duelist(
        RIVAL_ID,
        "Duel Rival",
        RIVAL_SPAWN,
        RIVAL_PATROL,
        // Catalog raider with retuned guns; its early collapse is authored
        // below as a once OnDamage scenario event rather than a hull field.
        ships::RAIDER_SHIP_ID,
        retuned(
            ShipDesignSource::prototype(ships::RAIDER_SHIP_ID),
            [
                ("pdc_port", rival_mount.clone()),
                ("pdc_starboard", rival_mount),
            ],
        ),
        None,
    ));
    let victor_patrol = ordered_patrol(VICTOR_PATROL_ORDER, VICTOR_ID, VICTOR_PATROL);
    // The winner leaves its loop for the finale mark. On the loop the torpedo
    // met it wherever the lap had reached, which depends on when the rival
    // fell and was behind a menu panel on most runs.
    let victor_hold = EventActionConfig::MoveShipTo(MoveShipToActionConfig {
        order: VICTOR_HOLD_ORDER.to_string(),
        ship: VICTOR_ID.to_string(),
        position: FINALE_MARK,
        arrival_standoff: Some(Meters(0.0)),
    });
    let rival_patrol = ordered_patrol(RIVAL_PATROL_ORDER, RIVAL_ID, RIVAL_PATROL);

    let timer = |key: &str, seconds: f64| {
        EventActionConfig::TimerStart(TimerStartActionConfig {
            key: key.to_string(),
            seconds: number(seconds),
        })
    };
    let forfeit = |id: &str| {
        EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
            id: id.to_string(),
            allegiance: Allegiance::Neutral,
        })
    };

    let events = vec![
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: stage
                .into_iter()
                .map(EventActionConfig::SpawnScenarioObject)
                // The scene poses its own camera: the reference backdrop
                // shot, dead on the arena center the duel fights over.
                .chain([
                    backdrop_camera(CAMERA_POS),
                    rock_scatter,
                    EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                        id: ARENA_ID.to_string(),
                        name: "Duel Arena".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                        radius: ARENA_RADIUS,
                    }),
                    set_number(VAR_DECIDED, 0.0),
                    timer(TIMER_RESPAWN, 0.5),
                    // Stall watchdog: a duelist can end up crippled without
                    // ever counting as DEFEATED: a rival that loses its
                    // flight computer and drifts out of the victor's leash
                    // reach freezes the cycle indefinitely. Every
                    // healthy cycle reloads the scenario long before this
                    // fires - and the reload re-arms it - so the watchdog
                    // only ever catches a wedged state.
                    timer(TIMER_WATCHDOG, 300.0),
                ])
                .collect(),
        },
        // The single spawn site for both duelists.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: None,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_RESPAWN.to_string(),
            })],
            // Actions flush in order, so each patrol resolves the ship spawned
            // immediately before it in this batch.
            actions: vec![
                spawn_victor,
                spawn_rival,
                victor_patrol.clone(),
                rival_patrol.clone(),
            ],
        },
        // A patrol order is one lap. Reissue each named order on completion so
        // scenario-owned movement holds through the fight. The winner's loop
        // ends at the decision, when the finale order replaces it.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnShipOrderComplete,
            once: None,
            filters: vec![
                EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                    order: Some(VICTOR_PATROL_ORDER.to_string()),
                    ship: Some(VICTOR_ID.to_string()),
                    kind: Some(ShipOrderKind::Patrol),
                }),
                // A lap that completes on the deciding frame must not put
                // the winner back on its loop over the finale order.
                number_equals(VAR_DECIDED, 0.0),
            ],
            actions: vec![victor_patrol],
        },
        // A completed move hands the helm back, and the AI would fly its own
        // patrol route out of the clear frame. An alignment keeps the helm
        // and burns no drive: the winner sits on the mark, bow to the
        // battery, broadside to the camera.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnShipOrderComplete,
            once: None,
            filters: vec![EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                order: Some(VICTOR_HOLD_ORDER.to_string()),
                ship: Some(VICTOR_ID.to_string()),
                kind: Some(ShipOrderKind::Move),
            })],
            actions: vec![EventActionConfig::ForceAlign(ForceAlignActionConfig {
                order: VICTOR_FACE_ORDER.to_string(),
                ship: VICTOR_ID.to_string(),
                look_at: BATTERY_POS,
                tolerance_degrees: 5.0,
            })],
        },
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnShipOrderComplete,
            once: None,
            filters: vec![EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                order: Some(RIVAL_PATROL_ORDER.to_string()),
                ship: Some(RIVAL_ID.to_string()),
                kind: Some(ShipOrderKind::Patrol),
            })],
            actions: vec![rival_patrol],
        },
        // The rival comes apart once it loses a fifth of its built health so
        // the duel's first half finishes on the first pass.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDamage,
            once: Some("rival_collapse".into()),
            filters: vec![
                entity(RIVAL_ID),
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::new_less_than(
                        VariableExpressionNode::new_term(VariableTermNode::new_factor(
                            VariableFactorNode::new_event_field("hp_fraction"),
                        )),
                        number(f64::from(RIVAL_COLLAPSE_THRESHOLD)),
                    ),
                )),
            ],
            actions: vec![EventActionConfig::DestroyShip(DestroyShipActionConfig {
                id: RIVAL_ID.to_string(),
            })],
        },
        // Act two, armed by the rival's defeat (destroyed OR neutralized -
        // AI stops shooting a neutralized wreck, so waiting for full
        // destruction could wait forever).
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDefeated,
            once: None,
            filters: vec![entity(RIVAL_ID), number_equals(VAR_DECIDED, 0.0)],
            actions: vec![
                set_number(VAR_DECIDED, 1.0),
                timer(TIMER_FINISHER_BEAT, 4.0),
                victor_hold.clone(),
            ],
        },
        // The forfeit rule, both ways: a duelist that crosses the arena wall
        // is out, and the act resolves as if it had lost. The leaver goes
        // NEUTRAL rather than being despawned - `update_ai_target` re-picks
        // every frame and keeps only HOSTILE candidates, so the hull still in
        // frame drops its lock the moment the other crosses. Neutral also
        // stops the leaver shooting back. Its scenario patrol order remains,
        // so the disqualified hull returns through the shot as a bystander; a
        // despawn would pop a ship out of the sky in full view.
        //
        // Both duelists SPAWN outside the arena and fly in, so the entry is
        // always an OnEnter first - a ship that never reaches the frame never
        // forfeits, and the defeat chain covers it.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnExit,
            once: None,
            filters: vec![
                entity_pair(ARENA_ID, RIVAL_ID),
                number_equals(VAR_DECIDED, 0.0),
            ],
            actions: vec![
                set_number(VAR_DECIDED, 1.0),
                forfeit(RIVAL_ID),
                // The rival is out, so the interceptor has won: the same beat its
                // defeat would have armed, and the finale plays unchanged.
                timer(TIMER_FINISHER_BEAT, 4.0),
                victor_hold,
            ],
        },
        // The mirror branch. There is no victor left in frame for the siege
        // torpedo to erase, so act two is skipped and the aftermath runs
        // straight into the hand-off on the usual eight-second drift.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnExit,
            once: None,
            filters: vec![
                entity_pair(ARENA_ID, VICTOR_ID),
                number_equals(VAR_DECIDED, 0.0),
            ],
            actions: vec![
                set_number(VAR_DECIDED, 1.0),
                forfeit(VICTOR_ID),
                timer(TIMER_RESET, 8.0),
            ],
        },
        // The finisher clock: launch at the winner and re-arm itself, so a
        // miss (or a launch skipped because the victor just died to a wreck
        // collision) retries instead of stalling the cycle. The re-arm is
        // LONGER than the ~16 s flight from the park, so exactly one siege
        // torpedo is ever in the air; a 12 s re-arm puts two of them up at
        // once. Expired keys are removed before dispatch, so the
        // self-restart is legal.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: None,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_FINISHER_BEAT.to_string(),
            })],
            actions: vec![
                // Hostile only for the kill window (see the battery's spawn
                // comment); the full reset restores the authored Neutral.
                EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
                    id: FINISHER_ID.to_string(),
                    allegiance: Allegiance::Enemy,
                }),
                EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
                    ship: FINISHER_ID.to_string(),
                    section: FINISHER_BAY.to_string(),
                    target: VICTOR_ID.to_string(),
                }),
                timer(TIMER_FINISHER_BEAT, 20.0),
            ],
        },
        // The victor loses the duel itself: there is no winner for the siege
        // torpedo to erase, so act two is skipped as in the forfeit above.
        // Without the latch this handler also runs when the victor loses its
        // last gun AFTER the rival fell, and the act ends with no torpedo.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDefeated,
            once: None,
            filters: vec![entity(VICTOR_ID), number_equals(VAR_DECIDED, 0.0)],
            actions: vec![set_number(VAR_DECIDED, 1.0), timer(TIMER_RESET, 8.0)],
        },
        // Act three: the victor is ERASED, by the torpedo or by anything
        // else. Stop the finisher clock and let the aftermath drift for a
        // beat - the wrecks stay in shot - then the menu turns. Destruction
        // keys it, not defeat: a winner neutralized by stray fire is still
        // in frame and the torpedo still has a ship to kill.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: None,
            filters: vec![entity(VICTOR_ID)],
            actions: vec![
                EventActionConfig::TimerCancel(TimerCancelActionConfig {
                    key: TIMER_FINISHER_BEAT.to_string(),
                }),
                timer(TIMER_RESET, 8.0),
            ],
        },
        // The act is done: the menu cuts to its next backdrop, whose load
        // despawns every scoped entity (wrecks, debris, in-flight ordnance -
        // runtime projectiles are scenario-scoped too).
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: None,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_RESET.to_string(),
            })],
            actions: vec![EventActionConfig::BackdropDone(BackdropDoneActionConfig)],
        },
        // The watchdog's own reset (see OnStart).
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: None,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_WATCHDOG.to_string(),
            })],
            actions: vec![EventActionConfig::BackdropDone(BackdropDoneActionConfig)],
        },
    ];

    ScenarioConfig {
        description: "An interceptor and a raider duel; a siege torpedo erases the winner; repeat."
            .to_string(),
        role: ScenarioRole::Backdrop,
        events,
        ..ScenarioConfig::new(
            super::MENU_DUEL_SCENARIO_ID.to_string(),
            "Duel Cycle".to_string(),
            cubemap,
            ScenarioWorldType::void(&[]),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rival_is_a_one_off_hull_that_collapses_early() {
        let assets = BaseContentAssets::from_paths();
        let scenario = menu_duel(&assets);
        let rival = scenario
            .events
            .iter()
            .flat_map(|event| &event.actions)
            .find_map(|action| match action {
                EventActionConfig::SpawnScenarioObject(object) if object.base.id == RIVAL_ID => {
                    let ScenarioObjectKind::Spaceship(ship) = &object.kind else {
                        panic!("duel_rival must be a ship");
                    };
                    Some(ship)
                }
                _ => None,
            })
            .expect("the duel must spawn its rival");
        let ShipDesignSource::Prototype { id, .. } = &rival.design else {
            panic!("the duel rival should reference the catalog raider blueprint");
        };
        assert_eq!(id.as_str(), ships::RAIDER_SHIP_ID);
        let has_early_collapse = scenario.events.iter().any(|event| {
            event.name == EventConfig::OnDamage
                && event.once.is_some()
                && event.actions.iter().any(|action| {
                    matches!(
                        action,
                        EventActionConfig::DestroyShip(DestroyShipActionConfig { id })
                            if id == RIVAL_ID
                    )
                })
        });
        assert!(
            has_early_collapse,
            "the set-piece rival must collapse early through an OnDamage handler"
        );
    }

    #[test]
    fn the_victor_flies_below_the_rival() {
        let highest_victor = VICTOR_PATROL
            .iter()
            .chain([&VICTOR_SPAWN])
            .map(|point| point.0.y)
            .fold(f32::NEG_INFINITY, f32::max);
        let lowest_rival = RIVAL_PATROL
            .iter()
            .chain([&RIVAL_SPAWN])
            .map(|point| point.0.y)
            .fold(f32::INFINITY, f32::min);
        assert!(
            highest_victor < lowest_rival,
            "dorsal-only mounts bear upward: a victor above the rival is masked through the merge"
        );
    }

    /// Where a world point lands in the backdrop frame, as fractions of its
    /// width and height from the top left corner.
    fn frame_fraction(point: Meters3, aspect: f32) -> Vec2 {
        let forward = (-CAMERA_POS.0).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let up = right.cross(forward);
        let ray = point.0 - CAMERA_POS.0;
        let depth = ray.dot(forward);
        let half_height = depth * (std::f32::consts::FRAC_PI_4 * 0.5).tan();
        Vec2::new(
            0.5 + 0.5 * ray.dot(right) / (half_height * aspect),
            0.5 - 0.5 * ray.dot(up) / half_height,
        )
    }

    #[test]
    fn the_finale_mark_is_clear_of_the_menu_panels() {
        for aspect in [4.0 / 3.0, 16.0 / 9.0] {
            let mark = frame_fraction(FINALE_MARK, aspect);
            assert!(
                (0.45..0.60).contains(&mark.x) && (0.20..0.40).contains(&mark.y),
                "at aspect {aspect} the torpedo hit lands at {mark}: the menu covers the right \
                 30% of the frame and the left 45% below mid height"
            );
        }
    }

    #[test]
    fn the_winner_leaves_its_loop_for_the_finale_mark() {
        let assets = BaseContentAssets::from_paths();
        let scenario = menu_duel(&assets);
        let decisions = scenario
            .events
            .iter()
            .filter(|event| {
                event.actions.iter().any(|action| {
                    matches!(
                        action,
                        EventActionConfig::TimerStart(config) if config.key == TIMER_FINISHER_BEAT
                    )
                }) && !matches!(event.name, EventConfig::OnTimerEnd)
            })
            .collect::<Vec<_>>();
        assert_eq!(
            decisions.len(),
            2,
            "a defeat and a forfeit arm the finisher"
        );
        for event in decisions {
            assert!(
                event.actions.iter().any(|action| {
                    matches!(
                        action,
                        EventActionConfig::MoveShipTo(config)
                            if config.ship == VICTOR_ID && config.position == FINALE_MARK
                    )
                }),
                "every decision that arms the finisher must send the winner to the finale mark"
            );
        }
    }

    #[test]
    fn only_the_victors_destruction_stops_the_finisher() {
        let assets = BaseContentAssets::from_paths();
        let scenario = menu_duel(&assets);
        let names_victor = |event: &ScenarioEventConfig| {
            event.filters.iter().any(|filter| {
                matches!(
                    filter,
                    EventFilterConfig::Entity(config)
                        if config.id.as_deref() == Some(VICTOR_ID) && config.other_id.is_none()
                )
            })
        };

        let stops: Vec<&ScenarioEventConfig> = scenario
            .events
            .iter()
            .filter(|event| {
                event.actions.iter().any(|action| {
                    matches!(
                        action,
                        EventActionConfig::TimerCancel(config) if config.key == TIMER_FINISHER_BEAT
                    )
                })
            })
            .collect();
        assert_eq!(stops.len(), 1, "one handler stops the finisher clock");
        assert!(
            matches!(stops[0].name, EventConfig::OnDestroyed) && names_victor(stops[0]),
            "a victor that loses its guns after the rival fell must still take the torpedo"
        );

        let latch = format!("{:?}", number_equals(VAR_DECIDED, 0.0));
        let defeats: Vec<&ScenarioEventConfig> = scenario
            .events
            .iter()
            .filter(|event| matches!(event.name, EventConfig::OnDefeated) && names_victor(event))
            .collect();
        assert_eq!(
            defeats.len(),
            1,
            "one handler ends the act on a victor defeat"
        );
        assert!(
            defeats[0]
                .filters
                .iter()
                .any(|filter| format!("{filter:?}") == latch),
            "a victor defeat ends the act only while the duel is undecided"
        );
    }

    #[test]
    fn both_duelists_hold_center_patrol_orders() {
        let assets = BaseContentAssets::from_paths();
        let scenario = menu_duel(&assets);

        for (ship, order, route) in [
            (VICTOR_ID, VICTOR_PATROL_ORDER, VICTOR_PATROL),
            (RIVAL_ID, RIVAL_PATROL_ORDER, RIVAL_PATROL),
        ] {
            let matching: Vec<&PatrolShipActionConfig> = scenario
                .events
                .iter()
                .flat_map(|event| &event.actions)
                .filter_map(|action| match action {
                    EventActionConfig::PatrolShip(config)
                        if config.ship == ship && config.order == order =>
                    {
                        Some(config)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                matching.len(),
                2,
                "{ship} needs one initial center patrol and one completion-loop patrol"
            );
            assert!(
                matching.iter().all(|config| config.waypoints == route),
                "{ship}'s ordered route must keep the authored center loop"
            );

            let repeat_handlers = scenario
                .events
                .iter()
                .filter(|event| {
                    matches!(event.name, EventConfig::OnShipOrderComplete)
                        && event.filters.iter().any(|filter| {
                            matches!(
                                filter,
                                EventFilterConfig::ShipOrder(config)
                                    if config.order.as_deref() == Some(order)
                                        && config.ship.as_deref() == Some(ship)
                                        && config.kind == Some(ShipOrderKind::Patrol)
                            )
                        })
                })
                .count();
            assert_eq!(
                repeat_handlers, 1,
                "{ship}'s completed lap must re-arm only its own patrol"
            );
        }
    }
}
