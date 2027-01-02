//! Asset references consumed by built-in content builders.

use bevy::prelude::{AudioSource, Image, WorldAsset};
use nova_gameplay::prelude::AssetRef;

/// The render-mesh asset references the section catalog needs, as `AssetRef`s.
///
/// The catalog itself (`standard_section_prototypes`) is defined ONCE and is agnostic to how
/// these refs were sourced. Production no longer builds sections from `GameAssets`
/// handles - it loads the serialized catalog (`assets/base/sections/base.content.nova`)
/// via `nova_modding`; the only remaining source is the RON generator/parity test,
/// which builds them from asset PATHS (`from_paths`) so the serialized section
/// configs carry authorable paths instead of opaque handles.
pub struct BaseContentAssets {
    /// Default built-in skybox.
    pub cubemap: AssetRef<Image>,
    /// Default procedural-asteroid surface texture.
    pub asteroid_texture: AssetRef<Image>,
    /// Standard hull mesh: one cell with a hatch on every face.
    pub hull: AssetRef<WorldAsset>,
    /// Cargo hull variant: caged freight bags, every face alike.
    pub hull_cargo: AssetRef<WorldAsset>,
    /// Tank hull variant: a pressure vessel in open frame rails.
    pub hull_tank: AssetRef<WorldAsset>,
    /// Station truss: an open girder cell, long axis Z.
    pub hull_truss: AssetRef<WorldAsset>,
    /// Station solar panel: a thin cell-wide panel on a spine along X.
    pub hull_solar_panel: AssetRef<WorldAsset>,
    /// The truss with two longerons cut and bent.
    pub hull_truss_bent: AssetRef<WorldAsset>,
    /// The cut end of a truss, whole at +Z.
    pub hull_truss_cut: AssetRef<WorldAsset>,
    /// The solar panel with torn sheets.
    pub hull_solar_panel_torn: AssetRef<WorldAsset>,
    /// The broken end of a solar wing, whole at -X.
    pub hull_solar_panel_cut: AssetRef<WorldAsset>,
    /// Beacon light: an amber lantern in a cage.
    pub light_beacon: AssetRef<WorldAsset>,
    /// Work light: two floodlight heads on a mast.
    pub light_work: AssetRef<WorldAsset>,
    /// Light bar: a beam with amber lamps on four sides.
    pub light_bar: AssetRef<WorldAsset>,
    /// Direction sign: a hexagon plate with lit chevrons.
    pub sign_direction: AssetRef<WorldAsset>,
    /// Mining drill: a stepped bit, out toward -Z.
    pub work_drill: AssetRef<WorldAsset>,
    /// Robotic arm: turntable, boom, forearm and hand, out toward -Z.
    pub work_arm: AssetRef<WorldAsset>,
    /// Pump on a pipe along Z.
    pub work_pump: AssetRef<WorldAsset>,
    /// Work rack: two shelves of drums, bottles and tools.
    pub work_rack: AssetRef<WorldAsset>,
    /// Controller core: the cable-wrapped computer cell.
    pub controller_core: AssetRef<WorldAsset>,
    /// Exposed bell body used by the basic thruster section.
    pub thruster_bell: AssetRef<WorldAsset>,
    /// Vectoring body used by the 3x3x2 drive.
    pub thruster_vector: AssetRef<WorldAsset>,
    /// Vectoring body used by the 5x5x3 capital drive.
    pub thruster_capital: AssetRef<WorldAsset>,
    /// The default PDC's parts (the gatling mount).
    pub turret_yaw: AssetRef<WorldAsset>,
    pub turret_pitch: AssetRef<WorldAsset>,
    pub turret_barrel: AssetRef<WorldAsset>,
    /// The twin PDC's parts: one barrel block, two muzzles.
    pub turret_twin_yaw: AssetRef<WorldAsset>,
    pub turret_twin_pitch: AssetRef<WorldAsset>,
    pub turret_twin_barrel: AssetRef<WorldAsset>,
    /// The stow housing both PDC mounts share: the pit the assembly sinks
    /// into, with the sliding lid nodes the `StowDoors` track drives.
    pub turret_housing: AssetRef<WorldAsset>,
    pub torpedo_bay: AssetRef<WorldAsset>,
    /// The spinal lance: one 1x1x3 body carrying the `charge_bolt` node the
    /// `Charge` track walks up the bore.
    pub railgun_lance: AssetRef<WorldAsset>,
    /// The sealed-hatch docking port: a 1x1x1 cell whose `dock_tube` node the
    /// `DockTube` track slides 0.5 out along the port face (-Z).
    pub dock_flush: AssetRef<WorldAsset>,
    /// The cargo intake: a 3x2x1 frame whose twelve `intake_slat_` nodes the
    /// `IntakeDoor` track folds aside from the door face (-Z).
    pub cargo_intake: AssetRef<WorldAsset>,
    /// The cargo canister an intake drops: a 0.94 x 0.58 x 0.58 cell cuboid,
    /// long axis X.
    pub cargo_canister: AssetRef<WorldAsset>,
    /// The mining emitter: a 1x1x1 casing whose `stow_lid_` doors the
    /// `StowDoors` track slides shut and whose `beam_tip` the `StowLift`
    /// track retracts behind them. The emitter face is -Z.
    pub mining_beam: AssetRef<WorldAsset>,

    /// The turret fire sound, authored the same `self:/` way as the meshes.
    /// Serialized into the section config's `fire_sound` field so base turrets
    /// ship + reference their weapon sound through the scheme pipeline;
    /// `base/sounds/turret_fire.wav` resolves to the same handle the global
    /// bank loads, so the audible result is unchanged.
    pub turret_fire_sound: AssetRef<AudioSource>,
    /// The twin mount's round. The same family one size up, and the size is
    /// carried by pitch: the body sits lower and the mount rings lower than
    /// the gatling's. Authored per MOUNT, not per damage type - a kinetic and
    /// a pierce twin are the same gun firing different ammunition.
    pub turret_twin_fire_sound: AssetRef<AudioSource>,
    /// The turret dry-fire click, authored like the fire sound.
    pub turret_dry_fire_sound: AssetRef<AudioSource>,
    /// The retractable housing rising: lids parting, then the assembly up.
    pub turret_stow_open_sound: AssetRef<AudioSource>,
    /// The same housing folding away. A separate recording, not the rise
    /// played backwards - the fold is unhurried where the rise is not.
    pub turret_stow_close_sound: AssetRef<AudioSource>,
    /// The torpedo bay launch sound.
    pub torpedo_launch_sound: AssetRef<AudioSource>,
    /// The bay's muzzle iris: one servo and six petals, played on both edges
    /// of the door's travel.
    pub torpedo_door_sound: AssetRef<AudioSource>,
    /// A cargo intake pushing a canister out of its door.
    pub cargo_eject_sound: AssetRef<AudioSource>,
    /// A cargo intake taking a canister into the hold, the salvage pickup.
    pub cargo_take_sound: AssetRef<AudioSource>,
    /// A docking clamp closing on the other hull.
    pub dock_clamp_sound: AssetRef<AudioSource>,
    /// A docking clamp letting go.
    pub dock_release_sound: AssetRef<AudioSource>,
    /// One mining beam pulse landing on the rock.
    pub mining_pulse_sound: AssetRef<AudioSource>,
    /// One mining beam pulse refused.
    pub mining_refusal_sound: AssetRef<AudioSource>,
    /// The mining emitter's lids parting.
    pub mining_door_open_sound: AssetRef<AudioSource>,
    /// The mining emitter's lids shutting.
    pub mining_door_close_sound: AssetRef<AudioSource>,
    /// The warhead. A hard front and a spray of fragments, distinct from
    /// [`Self::section_destroy_sound`] because a section failure is structural.
    pub torpedo_detonation_sound: AssetRef<AudioSource>,
    /// A torpedo breaking up on contact with its warhead unfired. A licensed
    /// recording (see `assets/base/sounds/README.md`).
    pub torpedo_dud_sound: AssetRef<AudioSource>,
    /// A torpedo shot down before it could fuze. A licensed recording.
    pub torpedo_intercept_sound: AssetRef<AudioSource>,
    /// A torpedo's drive lighting as its cold coast ends: a crack into a
    /// steady burn. A licensed recording.
    pub torpedo_ignition_sound: AssetRef<AudioSource>,
    /// A torpedo seating in the bay's rack as a reload batch lands: one heavy
    /// mechanical clunk. A licensed recording.
    pub torpedo_rack_sound: AssetRef<AudioSource>,
    /// The lance's discharge: the capacitor bank dumping, the slug leaving,
    /// and the hull taking the recoil, in the order the shot does them.
    pub railgun_fire_sound: AssetRef<AudioSource>,
    /// The lance's capacitor bank filling: a LOOP, played at a rate that rises
    /// with the charge, so the gun sounds like it is approaching the shot.
    pub railgun_charge_sound: AssetRef<AudioSource>,
    /// A shell going back into the lance: breech, rail, seat, lock. Written as
    /// four separable events so a pilot can hear how far through it is.
    pub railgun_reload_sound: AssetRef<AudioSource>,
    /// The slug arriving: one hard entry and the plating ringing behind it.
    pub railgun_impact_sound: AssetRef<AudioSource>,

    /// The ship's radar/lock/safety feedback cues, spoken from the root.
    pub ship_lock_on_sound: AssetRef<AudioSource>,
    pub ship_lock_off_sound: AssetRef<AudioSource>,
    pub ship_radar_deny_sound: AssetRef<AudioSource>,
    pub ship_radar_retarget_sound: AssetRef<AudioSource>,
    pub ship_safety_on_sound: AssetRef<AudioSource>,
    /// The threat alarm: a hostile has this ship in its combat lock.
    pub ship_warn_lock_sound: AssetRef<AudioSource>,
    /// The magazine gauge inside the cockpit, alongside the gun's own
    /// dead-trigger click out on the mount.
    pub ship_ammo_dry_sound: AssetRef<AudioSource>,
    /// The hull alarm. Everything `warn_lock` is, an octave down and half the
    /// speed - slower is more serious, which is the opposite of how alarms
    /// usually escalate and is why this one lands.
    pub ship_warn_hull_sound: AssetRef<AudioSource>,
    /// The ship's emergency klaxon: one call of 1.28 s that loops. A scenario
    /// plays it with `ScreenEffect`; no ship design names it.
    pub ship_alert_sound: AssetRef<AudioSource>,
    /// The ship computer breaks into a station computer: two and a half
    /// seconds, with two clean notes at the end. Only a scenario plays it.
    pub station_hack_sound: AssetRef<AudioSource>,
    /// One sweep of the ship's sensors: a ping of 2.4 s and what comes back. A
    /// scenario plays it with `ScreenEffect`.
    pub ship_scan_sound: AssetRef<AudioSource>,
    /// The kill stinger: the ship's torpedo got the kill.
    pub ship_kill_confirm_sound: AssetRef<AudioSource>,
    /// The closing tone: the ship's torpedo nearing its locked target.
    pub ship_torpedo_closing_sound: AssetRef<AudioSource>,
    /// The ship's RCS fine-adjust loop: plays while the RCS primitive burns,
    /// player- or autopilot-driven.
    pub ship_rcs_loop_sound: AssetRef<AudioSource>,
    /// A catalog section failing. Per-target, and it stays per-target: the
    /// structure lets go the same way whatever killed it.
    pub section_destroy_sound: AssetRef<AudioSource>,

    /// The whole SHIP coming apart, which is a different event from the last
    /// section dying: structural collapse fires once on the root and the peel
    /// that follows runs for several frames under it. Authored on the hull, not
    /// on a section, because no section owns it.
    pub ship_collapse_sound: AssetRef<AudioSource>,
    /// The thruster engine hums, one per drive size. Three loops on one
    /// recipe at 34 / 52 / 78 Hz, capital to basic to vector: a pilot should
    /// hear the SIZE of what just lit its engines, and pitch is the only thing
    /// separating them.
    pub thruster_loop_sound: AssetRef<AudioSource>,
    pub thruster_vector_loop_sound: AssetRef<AudioSource>,
    pub thruster_capital_loop_sound: AssetRef<AudioSource>,
    /// The decoration models a skin style scatters, generated from the recipes
    /// in `scripts/greeble-recipes/`. One kit per authored look.
    /// The ARMOURED kit: a belt down the straight edges, a boss on the outer
    /// corners, a flush hatch on the flat panels, the one blister that breaks
    /// the plane, a stub mast, a shuttered intake, a ready magazine, a chaff
    /// tube, an applique tile grid, and the white rounds-count tally beside
    /// the gun wells.
    pub greeble_armoured_ammo_stripes: AssetRef<WorldAsset>,
    pub greeble_armoured_applique: AssetRef<WorldAsset>,
    pub greeble_armoured_cap: AssetRef<WorldAsset>,
    pub greeble_armoured_chaff: AssetRef<WorldAsset>,
    pub greeble_armoured_hatch: AssetRef<WorldAsset>,
    pub greeble_armoured_intake: AssetRef<WorldAsset>,
    pub greeble_armoured_magazine: AssetRef<WorldAsset>,
    pub greeble_armoured_mast: AssetRef<WorldAsset>,
    pub greeble_armoured_sensor: AssetRef<WorldAsset>,
    pub greeble_armoured_strake: AssetRef<WorldAsset>,
    /// The CIVILIAN kit, which the `civilian` style scatters: a livery rail, a
    /// cabin window row and skylight strip, a raked fin, a fairing, a faired
    /// intake, door, tank blister and comms dish, an advert panel, a registry
    /// mark and a nav beacon. Every fixture is faired or painted, with no
    /// exposed machinery.
    pub greeble_civilian_beacon: AssetRef<WorldAsset>,
    pub greeble_civilian_dish: AssetRef<WorldAsset>,
    pub greeble_civilian_door: AssetRef<WorldAsset>,
    pub greeble_civilian_fairing: AssetRef<WorldAsset>,
    pub greeble_civilian_fin: AssetRef<WorldAsset>,
    pub greeble_civilian_livery: AssetRef<WorldAsset>,
    pub greeble_civilian_registry: AssetRef<WorldAsset>,
    pub greeble_civilian_skylight: AssetRef<WorldAsset>,
    pub greeble_civilian_stripe: AssetRef<WorldAsset>,
    pub greeble_civilian_tank: AssetRef<WorldAsset>,
    pub greeble_civilian_vent: AssetRef<WorldAsset>,
    pub greeble_civilian_windows: AssetRef<WorldAsset>,
    /// The INDUSTRIAL kit: exposed services, ribbing, radiators and paint. Seven
    /// pieces, one per rule of the `industrial` style.
    pub greeble_industrial_duct: AssetRef<WorldAsset>,
    pub greeble_industrial_hatch: AssetRef<WorldAsset>,
    pub greeble_industrial_hazard_band: AssetRef<WorldAsset>,
    pub greeble_industrial_louvre: AssetRef<WorldAsset>,
    pub greeble_industrial_radiator: AssetRef<WorldAsset>,
    pub greeble_industrial_ribbing: AssetRef<WorldAsset>,
    pub greeble_industrial_stack: AssetRef<WorldAsset>,
    /// The SALVAGE kit: mismatched patches, an irregular weld bead, exposed
    /// tankage and rigging, mixed fittings, a kinked whip, and a tow cleat.
    /// Fourteen pieces use material and placement, not higher density, to keep
    /// the style distinct.
    pub greeble_salvage_chain: AssetRef<WorldAsset>,
    pub greeble_salvage_cog_patch: AssetRef<WorldAsset>,
    pub greeble_salvage_dish: AssetRef<WorldAsset>,
    pub greeble_salvage_drum: AssetRef<WorldAsset>,
    pub greeble_salvage_grille: AssetRef<WorldAsset>,
    pub greeble_salvage_hook: AssetRef<WorldAsset>,
    pub greeble_salvage_hose: AssetRef<WorldAsset>,
    pub greeble_salvage_kills: AssetRef<WorldAsset>,
    pub greeble_salvage_net: AssetRef<WorldAsset>,
    pub greeble_salvage_patch_plate: AssetRef<WorldAsset>,
    pub greeble_salvage_patch_scab: AssetRef<WorldAsset>,
    pub greeble_salvage_patch_strip: AssetRef<WorldAsset>,
    pub greeble_salvage_weld_seam: AssetRef<WorldAsset>,
    pub greeble_salvage_whip: AssetRef<WorldAsset>,
}

impl BaseContentAssets {
    /// Generation source: the same asset paths `GameAssets` loads them from, so
    /// the serialized section configs carry authorable paths.
    pub fn from_paths() -> Self {
        Self {
            cubemap: AssetRef::from("self://textures/cubemap.png".to_string()),
            asteroid_texture: AssetRef::from("self://textures/asteroid.png".to_string()),
            hull: AssetRef::from("self://gltf/hull_personnel.glb#Scene0".to_string()),
            hull_cargo: AssetRef::from("self://gltf/hull_cargo.glb#Scene0".to_string()),
            hull_tank: AssetRef::from("self://gltf/hull_tank.glb#Scene0".to_string()),
            hull_truss: AssetRef::from("self://gltf/hull_truss.glb#Scene0".to_string()),
            hull_solar_panel: AssetRef::from("self://gltf/hull_solar_panel.glb#Scene0".to_string()),
            hull_truss_bent: AssetRef::from("self://gltf/hull_truss_bent.glb#Scene0".to_string()),
            hull_truss_cut: AssetRef::from("self://gltf/hull_truss_cut.glb#Scene0".to_string()),
            hull_solar_panel_torn: AssetRef::from(
                "self://gltf/hull_solar_panel_torn.glb#Scene0".to_string(),
            ),
            hull_solar_panel_cut: AssetRef::from(
                "self://gltf/hull_solar_panel_cut.glb#Scene0".to_string(),
            ),
            light_beacon: AssetRef::from("self://gltf/light_beacon.glb#Scene0".to_string()),
            light_work: AssetRef::from("self://gltf/light_work.glb#Scene0".to_string()),
            light_bar: AssetRef::from("self://gltf/light_bar.glb#Scene0".to_string()),
            sign_direction: AssetRef::from("self://gltf/sign_direction.glb#Scene0".to_string()),
            work_drill: AssetRef::from("self://gltf/work_drill.glb#Scene0".to_string()),
            work_arm: AssetRef::from("self://gltf/work_arm.glb#Scene0".to_string()),
            work_pump: AssetRef::from("self://gltf/work_pump.glb#Scene0".to_string()),
            work_rack: AssetRef::from("self://gltf/work_rack.glb#Scene0".to_string()),
            controller_core: AssetRef::from("self://gltf/core_wires.glb#Scene0".to_string()),
            thruster_bell: AssetRef::from("self://gltf/shell_bell.glb#Scene0".to_string()),
            thruster_vector: AssetRef::from("self://gltf/shell_vector.glb#Scene0".to_string()),
            thruster_capital: AssetRef::from("self://gltf/shell_capital.glb#Scene0".to_string()),
            turret_yaw: AssetRef::from("self://gltf/pdc_gatling_yaw.glb#Scene0".to_string()),
            turret_pitch: AssetRef::from("self://gltf/pdc_gatling_pitch.glb#Scene0".to_string()),
            turret_barrel: AssetRef::from("self://gltf/pdc_gatling_barrel.glb#Scene0".to_string()),
            turret_twin_yaw: AssetRef::from("self://gltf/pdc_twin_yaw.glb#Scene0".to_string()),
            turret_twin_pitch: AssetRef::from("self://gltf/pdc_twin_pitch.glb#Scene0".to_string()),
            turret_twin_barrel: AssetRef::from(
                "self://gltf/pdc_twin_barrel.glb#Scene0".to_string(),
            ),
            turret_housing: AssetRef::from("self://gltf/pdc_housing.glb#Scene0".to_string()),
            torpedo_bay: AssetRef::from("self://gltf/bay_tube.glb#Scene0".to_string()),
            railgun_lance: AssetRef::from("self://gltf/railgun_lance.glb#Scene0".to_string()),
            dock_flush: AssetRef::from("self://gltf/dock_flush.glb#Scene0".to_string()),
            cargo_intake: AssetRef::from(
                "self://gltf/intake_accordion_3x2x1.glb#Scene0".to_string(),
            ),
            cargo_canister: AssetRef::from(
                "self://gltf/cargo_canister_cuboid.glb#Scene0".to_string(),
            ),
            mining_beam: AssetRef::from("self://gltf/mining_beam_compact.glb#Scene0".to_string()),

            turret_fire_sound: AssetRef::from("self://sounds/turret_fire.wav".to_string()),
            turret_twin_fire_sound: AssetRef::from("self://sounds/pdc_twin_fire.wav".to_string()),
            turret_dry_fire_sound: AssetRef::from("self://sounds/dry_fire.wav".to_string()),
            turret_stow_open_sound: AssetRef::from("self://sounds/pdc_stow_open.wav".to_string()),
            turret_stow_close_sound: AssetRef::from("self://sounds/pdc_stow_close.wav".to_string()),
            torpedo_launch_sound: AssetRef::from("self://sounds/torpedo_launch.wav".to_string()),
            torpedo_door_sound: AssetRef::from("self://sounds/bay_door.wav".to_string()),
            cargo_eject_sound: AssetRef::from("self://sounds/cargo_eject.wav".to_string()),
            cargo_take_sound: AssetRef::from("self://sounds/salvage_pickup.wav".to_string()),
            dock_clamp_sound: AssetRef::from("self://sounds/dock_clamp.wav".to_string()),
            dock_release_sound: AssetRef::from("self://sounds/dock_release.wav".to_string()),
            mining_pulse_sound: AssetRef::from("self://sounds/mining_pulse.wav".to_string()),
            mining_refusal_sound: AssetRef::from("self://sounds/radar_deny.wav".to_string()),
            mining_door_open_sound: AssetRef::from(
                "self://sounds/mining_door_open.wav".to_string(),
            ),
            mining_door_close_sound: AssetRef::from(
                "self://sounds/mining_door_close.wav".to_string(),
            ),
            torpedo_detonation_sound: AssetRef::from(
                "self://sounds/torpedo_detonate.wav".to_string(),
            ),
            torpedo_dud_sound: AssetRef::from("self://sounds/torpedo_dud.wav".to_string()),
            torpedo_intercept_sound: AssetRef::from(
                "self://sounds/torpedo_intercept.wav".to_string(),
            ),
            torpedo_ignition_sound: AssetRef::from("self://sounds/torpedo_ignite.wav".to_string()),
            torpedo_rack_sound: AssetRef::from("self://sounds/torpedo_rack.wav".to_string()),
            railgun_fire_sound: AssetRef::from("self://sounds/railgun_fire.wav".to_string()),
            railgun_charge_sound: AssetRef::from("self://sounds/railgun_charge.wav".to_string()),
            railgun_reload_sound: AssetRef::from("self://sounds/railgun_reload.wav".to_string()),
            railgun_impact_sound: AssetRef::from("self://sounds/railgun_impact.wav".to_string()),

            ship_lock_on_sound: AssetRef::from("self://sounds/lock_on.wav".to_string()),
            ship_lock_off_sound: AssetRef::from("self://sounds/lock_off.wav".to_string()),
            ship_radar_deny_sound: AssetRef::from("self://sounds/radar_deny.wav".to_string()),
            ship_radar_retarget_sound: AssetRef::from(
                "self://sounds/radar_retarget.wav".to_string(),
            ),
            ship_safety_on_sound: AssetRef::from("self://sounds/safety_on.wav".to_string()),
            ship_warn_lock_sound: AssetRef::from("self://sounds/warn_lock.wav".to_string()),
            ship_ammo_dry_sound: AssetRef::from("self://sounds/ammo_dry.wav".to_string()),
            ship_warn_hull_sound: AssetRef::from("self://sounds/warn_hull.wav".to_string()),
            ship_alert_sound: AssetRef::from("self://sounds/ship_alert.wav".to_string()),
            station_hack_sound: AssetRef::from("self://sounds/station_hack.wav".to_string()),
            ship_scan_sound: AssetRef::from("self://sounds/ship_scan.wav".to_string()),
            ship_kill_confirm_sound: AssetRef::from("self://sounds/kill_confirm.wav".to_string()),
            ship_torpedo_closing_sound: AssetRef::from(
                "self://sounds/torpedo_closing.wav".to_string(),
            ),
            ship_rcs_loop_sound: AssetRef::from("self://sounds/rcs_loop.wav".to_string()),
            section_destroy_sound: AssetRef::from("self://sounds/explosion.wav".to_string()),
            ship_collapse_sound: AssetRef::from("self://sounds/destroy_ship.wav".to_string()),
            thruster_loop_sound: AssetRef::from("self://sounds/thruster_loop.wav".to_string()),
            thruster_vector_loop_sound: AssetRef::from(
                "self://sounds/thruster_vector_loop.wav".to_string(),
            ),
            thruster_capital_loop_sound: AssetRef::from(
                "self://sounds/thruster_capital_loop.wav".to_string(),
            ),
            greeble_armoured_ammo_stripes: AssetRef::from(
                "self://gltf/greebles/armoured_ammo_stripes.glb#Scene0".to_string(),
            ),
            greeble_armoured_applique: AssetRef::from(
                "self://gltf/greebles/armoured_applique.glb#Scene0".to_string(),
            ),
            greeble_armoured_cap: AssetRef::from(
                "self://gltf/greebles/armoured_cap.glb#Scene0".to_string(),
            ),
            greeble_armoured_chaff: AssetRef::from(
                "self://gltf/greebles/armoured_chaff.glb#Scene0".to_string(),
            ),
            greeble_armoured_hatch: AssetRef::from(
                "self://gltf/greebles/armoured_hatch.glb#Scene0".to_string(),
            ),
            greeble_armoured_intake: AssetRef::from(
                "self://gltf/greebles/armoured_intake.glb#Scene0".to_string(),
            ),
            greeble_armoured_magazine: AssetRef::from(
                "self://gltf/greebles/armoured_magazine.glb#Scene0".to_string(),
            ),
            greeble_armoured_mast: AssetRef::from(
                "self://gltf/greebles/armoured_mast.glb#Scene0".to_string(),
            ),
            greeble_armoured_sensor: AssetRef::from(
                "self://gltf/greebles/armoured_sensor.glb#Scene0".to_string(),
            ),
            greeble_armoured_strake: AssetRef::from(
                "self://gltf/greebles/armoured_strake.glb#Scene0".to_string(),
            ),
            greeble_civilian_beacon: AssetRef::from(
                "self://gltf/greebles/civilian_beacon.glb#Scene0".to_string(),
            ),
            greeble_civilian_dish: AssetRef::from(
                "self://gltf/greebles/civilian_dish.glb#Scene0".to_string(),
            ),
            greeble_civilian_door: AssetRef::from(
                "self://gltf/greebles/civilian_door.glb#Scene0".to_string(),
            ),
            greeble_civilian_fairing: AssetRef::from(
                "self://gltf/greebles/civilian_fairing.glb#Scene0".to_string(),
            ),
            greeble_civilian_fin: AssetRef::from(
                "self://gltf/greebles/civilian_fin.glb#Scene0".to_string(),
            ),
            greeble_civilian_livery: AssetRef::from(
                "self://gltf/greebles/civilian_livery.glb#Scene0".to_string(),
            ),
            greeble_civilian_registry: AssetRef::from(
                "self://gltf/greebles/civilian_registry.glb#Scene0".to_string(),
            ),
            greeble_civilian_skylight: AssetRef::from(
                "self://gltf/greebles/civilian_skylight.glb#Scene0".to_string(),
            ),
            greeble_civilian_stripe: AssetRef::from(
                "self://gltf/greebles/civilian_stripe.glb#Scene0".to_string(),
            ),
            greeble_civilian_tank: AssetRef::from(
                "self://gltf/greebles/civilian_tank.glb#Scene0".to_string(),
            ),
            greeble_civilian_vent: AssetRef::from(
                "self://gltf/greebles/civilian_vent.glb#Scene0".to_string(),
            ),
            greeble_civilian_windows: AssetRef::from(
                "self://gltf/greebles/civilian_windows.glb#Scene0".to_string(),
            ),
            greeble_industrial_duct: AssetRef::from(
                "self://gltf/greebles/industrial_duct.glb#Scene0".to_string(),
            ),
            greeble_industrial_hatch: AssetRef::from(
                "self://gltf/greebles/industrial_hatch.glb#Scene0".to_string(),
            ),
            greeble_industrial_hazard_band: AssetRef::from(
                "self://gltf/greebles/industrial_hazard_band.glb#Scene0".to_string(),
            ),
            greeble_industrial_louvre: AssetRef::from(
                "self://gltf/greebles/industrial_louvre.glb#Scene0".to_string(),
            ),
            greeble_industrial_radiator: AssetRef::from(
                "self://gltf/greebles/industrial_radiator.glb#Scene0".to_string(),
            ),
            greeble_industrial_ribbing: AssetRef::from(
                "self://gltf/greebles/industrial_ribbing.glb#Scene0".to_string(),
            ),
            greeble_industrial_stack: AssetRef::from(
                "self://gltf/greebles/industrial_stack.glb#Scene0".to_string(),
            ),
            greeble_salvage_chain: AssetRef::from(
                "self://gltf/greebles/salvage_chain.glb#Scene0".to_string(),
            ),
            greeble_salvage_cog_patch: AssetRef::from(
                "self://gltf/greebles/salvage_cog_patch.glb#Scene0".to_string(),
            ),
            greeble_salvage_dish: AssetRef::from(
                "self://gltf/greebles/salvage_dish.glb#Scene0".to_string(),
            ),
            greeble_salvage_drum: AssetRef::from(
                "self://gltf/greebles/salvage_drum.glb#Scene0".to_string(),
            ),
            greeble_salvage_grille: AssetRef::from(
                "self://gltf/greebles/salvage_grille.glb#Scene0".to_string(),
            ),
            greeble_salvage_hook: AssetRef::from(
                "self://gltf/greebles/salvage_hook.glb#Scene0".to_string(),
            ),
            greeble_salvage_hose: AssetRef::from(
                "self://gltf/greebles/salvage_hose.glb#Scene0".to_string(),
            ),
            greeble_salvage_kills: AssetRef::from(
                "self://gltf/greebles/salvage_kills.glb#Scene0".to_string(),
            ),
            greeble_salvage_net: AssetRef::from(
                "self://gltf/greebles/salvage_net.glb#Scene0".to_string(),
            ),
            greeble_salvage_patch_plate: AssetRef::from(
                "self://gltf/greebles/salvage_patch_plate.glb#Scene0".to_string(),
            ),
            greeble_salvage_patch_scab: AssetRef::from(
                "self://gltf/greebles/salvage_patch_scab.glb#Scene0".to_string(),
            ),
            greeble_salvage_patch_strip: AssetRef::from(
                "self://gltf/greebles/salvage_patch_strip.glb#Scene0".to_string(),
            ),
            greeble_salvage_weld_seam: AssetRef::from(
                "self://gltf/greebles/salvage_weld_seam.glb#Scene0".to_string(),
            ),
            greeble_salvage_whip: AssetRef::from(
                "self://gltf/greebles/salvage_whip.glb#Scene0".to_string(),
            ),
        }
    }
}
