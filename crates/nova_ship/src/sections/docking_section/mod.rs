//! The docking section: a telescoping port that locks two hulls together.
//!
//! A port is a 1x1x1 cell whose sleeve slides out along the section's own
//! outward axis (local -Z, the axis every section faces the world with). The
//! sleeve is ART: it never grows a collider and never changes what the hull
//! collides with, so two ports whose sleeves overlap are still two cells with
//! a gap between them. What actually holds the ships together is one avian
//! [`FixedJoint`](avian3d::prelude::FixedJoint) between their rigid-body
//! roots, created the instant the pair is accepted - before the sleeves move -
//! so the hulls cannot drift apart while the art plays.
//!
//! `DOCK` is offered only while a candidate pair exists ([`port`]) and the
//! target's combat state admits a dock ([`admission`]), both are revalidated
//! when the command executes, and `DOCK` pressed again by
//! either ship takes the joint away ([`connection`]). There is no station
//! service here: two ships are held in the pose they met in.
//!
//! A ship holds one dock; a station is a hub that holds one per port, and
//! the station with every hull docked at it is one assembly ([`connection`]).
//! An assembly has one helm. Between two ships it starts neutral, with the
//! partner flying the pair, and the player takes and hands it back with
//! `HELM`. A living station owns the helm of its assembly and refuses `HELM`;
//! a dead station hands it to the docked player at capture. The root that
//! drives flies the assembly as one body ([`assembly`]); the others are held,
//! the same shape the flight layer uses for an engaged autopilot: the loop
//! that is not in charge does not get to apply torque.

use avian3d::prelude::PhysicsSystems;
use bevy::prelude::*;
use nova_events::units::prelude::*;
use nova_gameplay::{asset_ref::AssetRef, prelude::*};

use crate::{
    flight::{ship_capabilities, ShipCapabilityQuery},
    prelude::*,
};

mod admission;
mod assembly;
mod beacon;
mod berth_room;
mod clear_dock;
mod connection;
mod port;
mod render;

pub use admission::{
    station_admission, DockAdmission, DockPressRefusal, DockPressRefusalType, DockRefusalType,
};
pub use assembly::DockedAssembly;
use assembly::{apply_docked_helm_wrench, measure_docked_assemblies};
pub(crate) use assembly::{assembly_root, assembly_roots, measure_docked_assembly};
pub use beacon::{StationBeacon, StationBeaconPort};
pub use berth_room::{
    berth_volume, box_corners, dock_berth_gap, CorridorSweep, DesignPort, PortExtent,
    DOCK_CORRIDOR_SKIN, DOCK_FINAL_LEG_ANGLE, DOCK_FINAL_LEG_LATERAL,
};
pub use clear_dock::{dock_at_clear_port, ClearDockRefusalType};
use connection::{
    end_undock_separations, on_docking_connection_request, on_docking_helm_request,
    on_docking_port_removed_release, on_docking_release_request, on_station_derelict_release_helm,
    on_station_docks_emptied, park_suppressed_docked_helms, release_broken_docking_connections,
};
pub use connection::{
    helm_on_capture, helm_request_admitted, restore_docking_connection, DockClamped,
    DockPartnerType, DockReleased, DockedHelmType, DockedPort, DockedShip, DockedStation,
    DockingConnection, DockingConnectionRequest, DockingHelmRequest, DockingReleaseRequest,
    DockingSystems, SavedJointFrame, StationDock, StationDocks, UndockSeparation,
};
pub(crate) use port::PORT_FACE;
pub use port::{DockingPair, DockingPorts, PortPose, BERTH_GAP, GAP_SLACK};
use render::{insert_docking_section_render, on_dock_clamped_light};

/// The `docking_section` spawners, its config, marker, port state, connection,
/// helm, assembly, candidate search and `DockingSectionPlugin`.
pub mod prelude {
    pub use super::{
        berth_volume, box_corners, dock_at_clear_port, dock_berth_gap, docking_section,
        helm_on_capture, helm_request_admitted, preview_docking_section,
        restore_docking_connection, station_admission, ClearDockRefusalType, CorridorSweep,
        DesignPort, DockAdmission, DockClamped, DockPartnerType, DockPressRefusal,
        DockPressRefusalType, DockRefusalType, DockReleased, DockedAssembly, DockedHelmType,
        DockedPort, DockedShip, DockedStation, DockingConnection, DockingConnectionRequest,
        DockingEnvelope, DockingHelmRequest, DockingPair, DockingPorts, DockingReleaseRequest,
        DockingSectionConfig, DockingSectionConfigHelper, DockingSectionMarker,
        DockingSectionPlugin, DockingSectionState, DockingSystems, PortExtent, PortPose,
        SavedJointFrame, StationBeacon, StationBeaconPort, StationDock, StationDocks,
        UndockSeparation, BERTH_GAP,
    };
}

/// Authorable config for a docking section.
///
/// The four numbers are the whole capture envelope: how far apart two port
/// faces may be, how far off exactly-opposed their axes may point, and how
/// fast the two hulls may be moving and turning relative to each other. A pair
/// is judged against the STRICTER of its two ports on every one of them, so a
/// delicate port cannot be docked into by a reckless one.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DockingSectionConfig {
    /// The render mesh of the port; defaults to the placeholder block.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh: Option<AssetRef<WorldAsset>>,
    /// Optional transform applied to the port's render mesh only (never the
    /// collider, never the port face the capture is measured from).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
    /// The sound the clamp makes as it closes: played once at the port of
    /// the hull that pressed `DOCK`, the instant the joint holds and before
    /// the sleeves move. Never played for a dock a Load or a sector thaw
    /// rebuilds. AUTHORED-OR-SILENT.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub clamp_sound: Option<AssetRef<AudioSource>>,
    /// The sound the clamp makes as it lets go: played once at the port of
    /// the hull that asked to be free, on `DOCK` pressed again or an AI
    /// release. A dock a destroyed port or a lost hull takes apart plays
    /// nothing; the damage is its own sound. AUTHORED-OR-SILENT.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub release_sound: Option<AssetRef<AudioSource>>,
    /// The widest gap between the two RETRACTED port faces that still
    /// captures. Measured face to face, not origin to origin: a port is
    /// judged by where its mouth is, not by where the cell it sits in is
    /// centred.
    ///
    /// The sleeve's travel is fixed and never fitted to the gap, so this is
    /// also a statement about the art: at the shipped 10 m the two extended
    /// sleeves meet exactly, and closer than that they overlap on purpose.
    pub capture_distance: Meters,
    /// How far off exactly-opposed the two outward axes may point, in
    /// degrees. Roll about the docking axis is NOT part of it: the ports are
    /// cylindrical, so how they are clocked cannot matter.
    pub capture_angle: f32,
    /// The fastest the two hulls may be closing (or separating) at, as the
    /// magnitude of their relative linear velocity.
    pub maximum_relative_speed: MetersPerSecond,
    /// The fastest the two hulls may be turning relative to each other, in
    /// degrees per second.
    pub maximum_relative_angular_speed: f32,
}

impl Default for DockingSectionConfig {
    /// The shipped port: a 10 m reach (one cell), a 15 degree cone, and a
    /// closing rate a hand-flown RCS approach can actually hit.
    fn default() -> Self {
        Self {
            render_mesh: None,
            render_mesh_transform: None,
            clamp_sound: None,
            release_sound: None,
            capture_distance: Meters(10.0),
            capture_angle: 15.0,
            maximum_relative_speed: MetersPerSecond(5.0),
            maximum_relative_angular_speed: 5.0,
        }
    }
}

impl DockingSectionConfig {
    /// The capture envelope this port flies, in engine units and radians.
    pub fn envelope(&self) -> DockingEnvelope {
        DockingEnvelope {
            capture_distance: self.capture_distance.to_engine(),
            capture_angle: self.capture_angle.to_radians(),
            maximum_relative_speed: self.maximum_relative_speed.to_engine(),
            maximum_relative_angular_speed: self.maximum_relative_angular_speed.to_radians(),
        }
    }
}

/// One port's capture envelope in the units the checks are made in: engine
/// units, engine units per second, and radians.
///
/// The conversion happens once per candidate test rather than per comparison,
/// and [`DockingEnvelope::strictest`] is the ONE place the "a pair is judged by
/// its tighter port" rule lives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockingEnvelope {
    /// The widest face gap a dock is offered at, engine units.
    pub capture_distance: f32,
    /// How far the two outward axes may be from opposed, radians.
    pub capture_angle: f32,
    /// The fastest the two hulls may be closing, engine units per second.
    pub maximum_relative_speed: f32,
    /// The same ceiling for their relative spin, radians per second.
    pub maximum_relative_angular_speed: f32,
}

impl DockingEnvelope {
    /// The tighter of two envelopes, field by field.
    pub fn strictest(self, other: Self) -> Self {
        Self {
            capture_distance: self.capture_distance.min(other.capture_distance),
            capture_angle: self.capture_angle.min(other.capture_angle),
            maximum_relative_speed: self
                .maximum_relative_speed
                .min(other.maximum_relative_speed),
            maximum_relative_angular_speed: self
                .maximum_relative_angular_speed
                .min(other.maximum_relative_angular_speed),
        }
    }
}

/// Tags a live or previewed docking port.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct DockingSectionMarker;

/// The port's full config, kept on the section entity. Read-only via `Deref`,
/// so the candidate search grades a pair with the same numbers the content
/// authored, exactly as the turret and the lance do.
#[derive(Component, Clone, Debug, Deref, Reflect)]
pub struct DockingSectionConfigHelper(DockingSectionConfig);

/// Where a port's sleeve is.
///
/// The mechanic owns this and the art follows it: the connection writes
/// [`Extending`](Self::Extending) on capture and [`Retracting`](Self::Retracting)
/// on release, and [`drive_docking_section_state`] turns that into the
/// [`SectionAnimationCue::DockTube`] target every frame. The driver also moves
/// a free port between [`Retracted`](Self::Retracted) and
/// [`Ready`](Self::Ready), as the player's `DOCK` becomes and stops being
/// available on it. A port whose content
/// authors no tube track still keeps the state honest - it simply arrives at
/// the far end the same frame, because there is nothing to travel.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub enum DockingSectionState {
    /// Stowed flush in the cell, or on the way there from
    /// [`Ready`](Self::Ready). The rest state.
    #[default]
    Retracted,
    /// Halfway out: the player's `DOCK` would take this free port now.
    Ready,
    /// Reaching for the other port.
    Extending,
    /// Fully out.
    Extended,
    /// Coming back in after a release. The port stays here while `DOCK` would
    /// still take it, so a sleeve let go of goes all the way in and comes out
    /// again only for a new approach.
    Retracting,
}

/// How far out a [`DockingSectionState::Ready`] sleeve stands, as a share of
/// its full travel.
const READY_REACH: f32 = 0.5;

impl DockingSectionState {
    /// The [`SectionAnimationCue::DockTube`] target this state holds the
    /// sleeve at.
    fn cue_target(self) -> f32 {
        match self {
            Self::Extending | Self::Extended => 1.0,
            Self::Ready => READY_REACH,
            Self::Retracted | Self::Retracting => 0.0,
        }
    }

    /// The state after this one. `ready` is whether the player's `DOCK` would
    /// take the port now, and `progress` where its sleeve is: `None` for a
    /// port with no authored track, which has nothing to wait for.
    fn next(self, ready: bool, progress: Option<f32>) -> Self {
        match self {
            Self::Retracted if ready => Self::Ready,
            Self::Ready if !ready => Self::Retracted,
            Self::Extending if progress.is_none_or(|p| p >= 1.0) => Self::Extended,
            Self::Retracting if !ready && progress.is_none_or(|p| p <= 0.0) => Self::Retracted,
            other => other,
        }
    }
}

/// A live docking port: the art, plus the sleeve state a connection steers.
pub fn docking_section(config: DockingSectionConfig) -> impl Bundle {
    trace!("docking_section: config {:?}", config);

    (
        preview_docking_section(config),
        DockingSectionState::Retracted,
    )
}

/// The render-only half of a port: what an editor view needs to LOOK like a
/// docking section, with no sleeve state, so a preview can never capture.
pub fn preview_docking_section(config: DockingSectionConfig) -> impl Bundle {
    trace!("preview_docking_section: config {:?}", config);

    (
        DockingSectionMarker,
        SectionClass::Docking,
        SectionRenderMeshTransform(config.render_mesh_transform),
        DockingSectionRenderMesh(config.render_mesh.clone()),
        DockingSectionConfigHelper(config),
    )
}

#[derive(Component, Clone, Debug, Deref, DerefMut, Reflect)]
struct DockingSectionRenderMesh(#[reflect(ignore)] Option<AssetRef<WorldAsset>>);

/// Hold every port's sleeve where its state says, and move each port on to its
/// next state ([`DockingSectionState::next`]).
///
/// The two ready ports are the pair the player's `DOCK` would take, by the
/// tests that light the DOCK chip: the capability, the travel lock, the
/// target's admission and [`DockingPorts::best_candidate`]. A target that
/// refuses the dock therefore keeps its sleeves in, however well the ports
/// line up.
///
/// Render clock, ahead of [`SectionAnimationSystems`], so a target written
/// here is travelled the same frame instead of the next one. The arrival test
/// reads the progress that pass left behind, which is why a port with no
/// authored track (a headless fixture, a section whose art has not landed)
/// settles immediately: `cue_progress` is `None` and there is nothing to wait
/// for.
///
/// The animation component is OPTIONAL for the same reason. A spawned section
/// always carries one (`base_section`), but the state machine is the
/// mechanic's and must not be able to stall on a port that is missing its
/// art: a sleeve with nothing to move has already arrived.
fn drive_docking_section_state(
    mut q_ports: Query<
        (
            Entity,
            &mut DockingSectionState,
            Option<&mut SectionAnimations>,
        ),
        With<DockingSectionMarker>,
    >,
    q_player: Query<
        (Entity, &TravelLock),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<StationMarker>,
        ),
    >,
    q_capabilities: ShipCapabilityQuery,
    admission: DockAdmission,
    ports: DockingPorts,
) {
    let ready = q_player.single().ok().and_then(|(ship, travel)| {
        let target = travel.0?;
        if !ship_capabilities(ship, &q_capabilities).dock_enabled || !admission.admits(ship, target)
        {
            return None;
        }
        let pair = ports.best_candidate(ship, target)?;
        Some([pair.first_section, pair.second_section])
    });
    for (section, mut state, animations) in &mut q_ports {
        let progress = match animations {
            Some(mut animations) => {
                animations.set_cue(SectionAnimationCue::DockTube, state.cue_target());
                animations.cue_progress(SectionAnimationCue::DockTube)
            }
            None => None,
        };
        let next = state.next(ready.is_some_and(|pair| pair.contains(&section)), progress);
        if next != *state {
            *state = next;
        }
    }
}

/// Adds docking: the candidate search's data, the connection lifecycle, the
/// sleeve state driver and (when `render`) the port's body.
#[derive(Default)]
pub struct DockingSectionPlugin {
    /// Whether the render-side half is added (false on headless servers).
    pub render: bool,
}

impl Plugin for DockingSectionPlugin {
    fn build(&self, app: &mut App) {
        trace!("DockingSectionPlugin: build");

        app.register_type::<DockingSectionMarker>();
        app.register_type::<DockingSectionState>();
        app.register_type::<DockedPort>();
        app.register_type::<DockedShip>();
        app.register_type::<DockedStation>();
        app.register_type::<StationDock>();
        app.register_type::<StationDocks>();
        app.register_type::<DockingConnection>();
        app.register_type::<DockedAssembly>();
        app.register_type::<UndockSeparation>();
        app.add_message::<DockPressRefusal>();

        connection::register_drop_pair_contacts(app);
        app.add_observer(on_docking_connection_request);
        app.add_observer(on_docking_release_request);
        app.add_observer(on_docking_helm_request);
        app.add_observer(on_docking_port_removed_release);
        app.add_observer(on_station_derelict_release_helm);
        app.add_observer(on_station_docks_emptied);

        app.add_systems(
            FixedUpdate,
            (release_broken_docking_connections, end_undock_separations)
                .in_set(DockingSystems::Release),
        );
        app.add_systems(
            FixedUpdate,
            (measure_docked_assemblies, park_suppressed_docked_helms)
                .chain()
                .in_set(DockingSystems::Assembly),
        );
        // After the PD has computed this tick's torque, in the section pass
        // where every other docked-root force lands.
        app.add_systems(
            FixedUpdate,
            apply_docked_helm_wrench.in_set(super::SpaceshipSectionSystems),
        );

        // Release, then measure, then everything that flies: the controller
        // stack tunes against the assembly, the flight layer (after the
        // stack) plans with it, and the PD reads it. A hull released this
        // tick flies this tick on its own numbers. Declared here, from the
        // side that cares, exactly as the flight layer declares its own edge
        // against the controller.
        app.configure_sets(
            FixedUpdate,
            (
                DockingSystems::Release,
                DockingSystems::Assembly,
                ControllerSectionSystems::SyncStack,
            )
                .chain(),
        );
        app.configure_sets(
            FixedUpdate,
            DockingSystems::Assembly.before(super::SpaceshipSectionSystems),
        );

        app.add_systems(
            Update,
            drive_docking_section_state.before(SectionAnimationSystems),
        );
        // At the start of the fixed tick, before any fixed system reads the
        // docks, and in the schedule `PhysicsPlugins` runs in, after every
        // system that docks or undocks in the tick and before the step.
        app.add_systems(FixedFirst, connection::order_docking_joints);
        app.add_systems(
            FixedPostUpdate,
            connection::order_docking_joints.in_set(PhysicsSystems::First),
        );

        if self.render {
            app.init_resource::<PlaceholderArt>();
            app.register_type::<StationBeacon>();
            app.register_type::<StationBeaconPort>();
            app.add_observer(insert_docking_section_render);
            app.add_observer(on_dock_clamped_light);
            app.add_systems(
                Update,
                (beacon::light_station_ports, beacon::pulse_station_beacons).chain(),
            );
        }
    }
}

#[cfg(test)]
mod tests;
