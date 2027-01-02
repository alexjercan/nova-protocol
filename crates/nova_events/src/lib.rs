//! `nova_events` is the event vocabulary shared between gameplay and the
//! scenario engine. It defines the game-event kinds a scenario reacts to -
//! `OnStartEvent`, `OnUpdateEvent`, `OnDefeatedEvent`, `OnDestroyedEvent`,
//! `OnNeutralizedEvent`, area, orbit-lifecycle, lock, docking-lifecycle,
//! ship-order-completion, and timer events - and identity components that
//! tag scenario objects so filters can find them (`EntityId`, `EntityTypeName`). It is
//! engine-light glue: `nova_gameplay` emits these events and `nova_scenario`
//! filters and dispatches on them. It also owns the [`engine`] that queues and
//! dispatches those events.
//!
//! It also owns [`units`], the physical quantities Nova authors and reasons in,
//! [`scale`], the structural load limit, and [`generated`], the world grid
//! cell and the typed id of a body a generator placed in one. Those are not
//! events; they live here because this is the deepest crate BOTH the physics
//! side (`nova_ship`) and the display side (`nova_ui`) can reach, the scale
//! has to have exactly one definition in the workspace, and a generated id is
//! minted by `nova_world` above `nova_scenario`, which resolves it.
#![warn(missing_docs)]

use bevy::prelude::*;
use nova_events_macros::EventKind;

use crate::engine::*;

pub mod engine;
pub mod generated;
pub mod scale;
pub mod units;

/// Glob-import surface: `use nova_events::prelude::*` brings the entity-identity
/// components, every `On*Event`/`On*EventInfo` pair, the reflect-field name and
/// well-known type-name constants, the physical quantity types and the
/// world-scale constants, and the event engine into scope.
pub mod prelude {
    // The derive expands to `impl EventKind for #name`, so the TRAIT must
    // be in scope wherever the derive is used. Keep the two exported together.
    pub use nova_events_macros::EventKind;

    pub use super::{
        engine::{
            CommandsGameEventExt, EventAction, EventFilter, EventHandler, EventHandlerIndex,
            EventKind, EventWorld, GameEvent, GameEventField, GameEventInfo, GameEventsPlugin,
            HandlerRetired,
        },
        generated::{
            GeneratedBodyId, NotAGeneratedBodyId, NotASectorCoord, SectorCoord,
            WorldExtentFaultType, WorldExtentType, OWNED_HULL_STEM,
        },
        scale::LOAD_LIMIT,
        units::prelude::*,
        ActionRefusedEventInfo, AddedEventInfo, CargoEventInfo, CinematicEventInfo,
        ComponentLockEventInfo, CraftedEventInfo, CreditChangeCauseType, CreditsChangedEventInfo,
        DockingEventInfo, EntityId, EntityTypeName, EscortHiredEventInfo, GoalStepEventInfo,
        ItemTradeType, ItemUsedEventInfo, JobDropCauseType, JobDroppedEventInfo, JobEventInfo,
        JobHandedInEventInfo, LockEventInfo, MinedEventInfo, OnActionRefusedEvent, OnAddedEvent,
        OnAutopilotCanceledEvent, OnCinematicFinishedEvent, OnCinematicSkippedEvent,
        OnCombatLockEndEvent, OnCombatLockStartEvent, OnComponentLockEvent, OnControlSwitchedEvent,
        OnCraftedEvent, OnCreditsChangedEvent, OnDefeatedEvent, OnDefeatedEventInfo,
        OnDestroyedEvent, OnDestroyedEventInfo, OnDockedEvent, OnEnterEvent, OnEnterEventInfo,
        OnEscortHiredEvent, OnExitEvent, OnExitEventInfo, OnFleetOrderEvent, OnGivenEvent,
        OnGoalStepDoneEvent, OnGoalStepHandedInEvent, OnGotoCompleteEvent, OnGotoCompleteEventInfo,
        OnGotoStartEvent, OnHelmReleasedEvent, OnHelmTakenEvent, OnInterfaceOpenedEvent,
        OnInterfaceOpenedEventInfo, OnItemUsedEvent, OnJettisonedEvent, OnJobAcceptedEvent,
        OnJobDoneEvent, OnJobDroppedEvent, OnJobHandedInEvent, OnMatchCompleteEvent, OnMinedEvent,
        OnMiningMissedEvent, OnNeutralizedEvent, OnNeutralizedEventInfo, OnOrbitEndEvent,
        OnOrbitLapEvent, OnOrbitStableEvent, OnOrbitStartEvent, OnOrbitUnstableEvent,
        OnOutcomeEvent, OnOutcomeEventInfo, OnPickedUpEvent, OnPointDefenseBlockedEvent,
        OnRebuiltEvent, OnRefurbishedEvent, OnRelationChangedEvent, OnReloadedEvent,
        OnRepairedEvent, OnResearchedEvent, OnResumeEvent, OnResumeEventInfo, OnSectionBoundEvent,
        OnSectorEnteredEvent, OnShipOrderCanceledEvent, OnShipOrderCanceledEventInfo,
        OnShipOrderCompleteEvent, OnShipOrderCompleteEventInfo, OnShipOrderFailedEvent,
        OnShipOrderFailedEventInfo, OnShipOrderInterruptedEvent, OnShipOrderInterruptedEventInfo,
        OnShipOrderResumedEvent, OnShipOrderResumedEventInfo, OnStartEvent, OnStartEventInfo,
        OnStationBoughtEvent, OnStationOrderEvent, OnStopCompleteEvent, OnStopCompleteEventInfo,
        OnStoredEvent, OnStrippedEvent, OnTakenEvent, OnTimerEndEvent, OnTimerEndEventInfo,
        OnTradedEvent, OnTravelLockEndEvent, OnTravelLockStartEvent, OnUndockedEvent,
        OnUpdateEvent, OnUpdateEventInfo, OnWithdrawnEvent, OrbitEventInfo, OrderEventInfo,
        RebuiltEventInfo, RelationChangedEventInfo, ReloadedEventInfo, RepairedEventInfo,
        ResearchedEventInfo, ScenarioAddressableMarker, SectionBoundEventInfo,
        SectorEnteredEventInfo, ShipOrderKind, StationBoughtEventInfo, StorageEventInfo,
        StrippedEventInfo, TradedEventInfo, ANCHOR_TYPE_NAME, ASTEROID_TYPE_NAME, BEACON_TYPE_NAME,
        CANISTER_FIELD_NAME, CINEMATIC_KEY_FIELD_NAME, CLOUD_TYPE_NAME, CREDIT_CAUSE_FIELD_NAME,
        CURRENT_CREDITS_FIELD_NAME, DELTA_CREDITS_FIELD_NAME, DERELICT_STATION_TYPE_NAME,
        ENTITY_ID_COMPONENT_NAME, ENTITY_OTHER_ID_COMPONENT_NAME,
        ENTITY_OTHER_TYPE_NAME_COMPONENT_NAME, ENTITY_TYPE_NAME_COMPONENT_NAME,
        ICE_FIELD_TYPE_NAME, ITEM_COUNT_FIELD_NAME, ITEM_FIELD_NAME, JOB_DROP_CAUSE_FIELD_NAME,
        JOB_KIND_FIELD_NAME, JOB_POST_KEY_FIELD_NAME, JOB_REWARD_FIELD_NAME,
        JOB_STATION_FIELD_NAME, LIGHT_TYPE_NAME, LIVING_STATION_TYPE_NAME, LOCK_ALIAS,
        PLANET_TYPE_NAME, PLAYER_ALIAS, PREVIOUS_CREDITS_FIELD_NAME, PRICE_FIELD_NAME,
        REFUSAL_REASON_FIELD_NAME, REFUSED_ACTION_FIELD_NAME, RELATION_CIVILIZATION_FIELD_NAME,
        RELATION_FROM_FIELD_NAME, RELATION_TO_FIELD_NAME, SECTION_FIELD_NAME, SECTOR_FIELD_NAME,
        SECTOR_FROM_FIELD_NAME, SHIP_ORDER_FIELD_NAME, SHIP_ORDER_KIND_FIELD_NAME,
        SPACESHIP_TYPE_NAME, TIMER_KEY_FIELD_NAME, TRADE_FIELD_NAME,
    };
}

/// The terminal's ship target for the hull the player controls now, whatever
/// its real id. Content may not author an object under this id: lint refuses
/// it, so the keyword never shadows a real hull.
pub const PLAYER_ALIAS: &str = "@player";

/// The terminal's ship target for the hull the player's travel lock is on,
/// reserved as [`PLAYER_ALIAS`] is.
pub const LOCK_ALIAS: &str = "@lock";

/// Component tagging a scenario object with its scenario id, so event filters can
/// find it by name. Inserted by `nova_gameplay`/`nova_scenario` when spawning
/// scenario objects.
#[derive(
    Component, Debug, Clone, Default, Deref, DerefMut, Reflect, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct EntityId(pub String);

impl EntityId {
    /// Build an [`EntityId`] from anything convertible to a `String`.
    pub fn new<S: Into<String>>(s: S) -> Self {
        EntityId(s.into())
    }
}

/// Marker that an entity's [`EntityId`] is an AUTHORED id, so a scenario
/// action or an authored directive may address it by name.
///
/// A capability, not an exemption: an entity is addressable only when a
/// scenario author named it, so a spawner that forgets this marker loses a
/// lookup loudly instead of silently joining the authored namespace. Being
/// scoped to the session is not enough. A streamed sector and the bodies in
/// it are scoped - unloading must take them - and they carry generated ids
/// like `sector_0_0_0_body_0`, which nobody wrote.
///
/// It lives here, beside [`EntityId`], because the rule has to be readable
/// from every crate that resolves one. `nova_scenario` filters its own
/// actions on it, and so does `nova_ship`, which is BELOW `nova_scenario`
/// and resolves an authored well target of an orbit directive or an Orbit
/// helm order. A live-world surface that discovers entities rather than being
/// told their names - the `cmd>` shell's completion, a nearest-well orbit
/// target - deliberately does not filter on it.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScenarioAddressableMarker;

/// Reflect field name for the acting entity's id (the `id` key in event info).
pub const ENTITY_ID_COMPONENT_NAME: &str = "id";
/// Reflect field name for the acting entity's type name (`type_name`).
pub const ENTITY_TYPE_NAME_COMPONENT_NAME: &str = "type_name";
/// Reflect field name for the other entity's id (`other_id`) in pair events.
pub const ENTITY_OTHER_ID_COMPONENT_NAME: &str = "other_id";
/// Reflect field name for the other entity's type name (`other_type_name`).
pub const ENTITY_OTHER_TYPE_NAME_COMPONENT_NAME: &str = "other_type_name";
/// Field name for a timer event's scenario-local key.
pub const TIMER_KEY_FIELD_NAME: &str = "key";
/// Field name for a cinematic event's scenario-local key.
///
/// Named for the SUBJECT, like `order` and `kind`, and deliberately not `key`:
/// a payload field is what a filter reads, so two events spelling two different
/// identities the same way let a `Timer` filter answer a scene's ending. The
/// creator reference documents this field as `cinematic`.
pub const CINEMATIC_KEY_FIELD_NAME: &str = "cinematic";
/// Field name for a completed ship order's authored key.
pub const SHIP_ORDER_FIELD_NAME: &str = "order";
/// Field name for a completed ship order's [`ShipOrderKind`].
pub const SHIP_ORDER_KIND_FIELD_NAME: &str = "kind";

/// Component tagging a scenario object with its type name, so event filters can
/// match on kind. Inserted alongside [`EntityId`] when spawning scenario objects.
#[derive(Component, Debug, Clone, Default, Deref, DerefMut, Reflect)]
pub struct EntityTypeName(pub String);

impl EntityTypeName {
    /// Build an [`EntityTypeName`] from anything convertible to a `String`.
    pub fn new<S: Into<String>>(s: S) -> Self {
        EntityTypeName(s.into())
    }
}

// The well-known type names live HERE, beside the component that carries them,
// rather than beside the `nova_scenario` object that spawns each one. They are
// a contract between the spawner and every reader, and a reader (`nova_interface`'s
// map, `nova_gameplay`'s integrity tests) must not depend on `nova_scenario` to
// name one. This crate is the floor both sides already stand on.
/// [`EntityTypeName`] value for an authored anchor.
pub const ANCHOR_TYPE_NAME: &str = "anchor";
/// [`EntityTypeName`] value for an authored asteroid.
pub const ASTEROID_TYPE_NAME: &str = "asteroid";
/// [`EntityTypeName`] value for an authored beacon.
pub const BEACON_TYPE_NAME: &str = "beacon";
/// [`EntityTypeName`] value for an authored decorative ice field.
pub const ICE_FIELD_TYPE_NAME: &str = "ice_field";
/// [`EntityTypeName`] value for an authored dust or gas cloud.
pub const CLOUD_TYPE_NAME: &str = "cloud";
/// [`EntityTypeName`] value for an authored light.
pub const LIGHT_TYPE_NAME: &str = "light";
/// [`EntityTypeName`] value for an authored planet.
pub const PLANET_TYPE_NAME: &str = "planet";
/// [`EntityTypeName`] value for an authored spaceship.
pub const SPACESHIP_TYPE_NAME: &str = "spaceship";
/// [`EntityTypeName`] value for a station that lives: it trades, stores,
/// refits and defends itself. A station is a hull with a post, so a filter on
/// `spaceship` never sees one.
pub const LIVING_STATION_TYPE_NAME: &str = "living_station";
/// [`EntityTypeName`] value for a dead station: spawned derelict, or a living
/// one that lost its last turret. It offers nothing and is loot.
pub const DERELICT_STATION_TYPE_NAME: &str = "derelict_station";

/// Event kind fired once when a keyed scenario timer ends (`ontimerend`).
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ontimerend")]
#[event_info(OnTimerEndEventInfo)]
pub struct OnTimerEndEvent;

/// Payload for [`OnTimerEndEvent`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnTimerEndEventInfo {
    /// Scenario-local key of the timer that ended.
    pub key: String,
}

/// Event kind fired once when a scenario cinematic ends for ANY reason
/// (`oncinematicfinished`): its last beat ran, the player skipped it, a
/// `CancelCinematic` stopped it, or a step blew its deadline.
///
/// The scene's post-state - camera released, control returned, the objective
/// the scene was hiding - is authored against this one event, so it lands on
/// every path out of the scene rather than only the patient one.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncinematicfinished")]
#[event_info(CinematicEventInfo)]
pub struct OnCinematicFinishedEvent;

/// Event kind fired when the player skips a cinematic (`oncinematicskipped`),
/// immediately before its [`OnCinematicFinishedEvent`].
///
/// Carries only what the skip has to CATCH UP: the world the unplayed beats
/// would have left behind. Everything both paths share belongs on the finish.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncinematicskipped")]
#[event_info(CinematicEventInfo)]
pub struct OnCinematicSkippedEvent;

/// Payload for [`OnCinematicFinishedEvent`] and [`OnCinematicSkippedEvent`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct CinematicEventInfo {
    /// Scenario-local key of the cinematic that ended, carried under
    /// [`CINEMATIC_KEY_FIELD_NAME`].
    #[serde(rename = "cinematic")]
    pub key: String,
}

/// Event kind fired once when the scenario's outcome shows (`onoutcome`).
///
/// A scenario that listens for it plays on under the outcome screen while a
/// cinematic that its handler started runs. Any other scenario freezes at once.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onoutcome")]
#[event_info(OnOutcomeEventInfo)]
pub struct OnOutcomeEvent;

/// Payload for [`OnOutcomeEvent`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnOutcomeEventInfo {
    /// `true` for a victory, `false` for a defeat.
    pub victory: bool,
}

/// Event kind fired once when the scenario starts (`onstart`); carries
/// [`OnStartEventInfo`]. `nova_scenario` uses it to run start triggers.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstart")]
#[event_info(OnStartEventInfo)]
pub struct OnStartEvent;

/// Payload for [`OnStartEvent`] - empty (the start event carries no operands).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnStartEventInfo;

/// Event kind fired once when a saved world's scenario is loaded again
/// (`onresume`); carries [`OnResumeEventInfo`]. It fires INSTEAD of
/// [`OnStartEvent`] on a resumed load: the saved state (objectives,
/// variables, timers, story, readouts, marks) is already restored when it
/// fires, so its handler spawns what the save does not carry, such as the
/// player and the lights, and never re-seeds scenario state.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onresume")]
#[event_info(OnResumeEventInfo)]
pub struct OnResumeEvent;

/// Payload for [`OnResumeEvent`] - empty (the resume event carries no
/// operands).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnResumeEventInfo;

/// Event kind fired once when a ship is defeated (`ondefeated`) by either
/// neutralization or direct physical destruction. Later destruction of an
/// already-neutralized wreck does not fire it again.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ondefeated")]
#[event_info(OnDefeatedEventInfo)]
pub struct OnDefeatedEvent;

/// Payload for [`OnDefeatedEvent`]: the defeated ship's scenario id and type
/// name (RON keys `id` / `type_name`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnDefeatedEventInfo {
    /// Scenario id of the defeated ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of the defeated ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
}

/// A damage pulse decreased a ship's aggregate hull health.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ondamage")]
#[event_info(OnHullDamageEventInfo)]
pub struct OnHullDamageEvent;

/// The damaged ship and its post-damage aggregate health.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnHullDamageEventInfo {
    /// Scenario object ID.
    pub id: String,
    /// Scenario entity type name.
    pub type_name: String,
    /// Remaining health divided by the hull's pinned maximum health.
    pub hp_fraction: f32,
}

/// Event kind fired when a scenario object is destroyed (`ondestroyed`); carries
/// [`OnDestroyedEventInfo`] naming the destroyed entity.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ondestroyed")]
#[event_info(OnDestroyedEventInfo)]
pub struct OnDestroyedEvent;

/// Payload for [`OnDestroyedEvent`]: the destroyed entity's scenario id, type
/// name and whether the player controlled it (RON keys `id` / `type_name` /
/// `controlled`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnDestroyedEventInfo {
    /// Scenario id of the destroyed entity.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of the destroyed entity.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// The player controlled the entity when it was destroyed: the ship or
    /// station root that carried the player marker. A Switch moves the
    /// control and leaves every id in place, so a scenario that ends on the
    /// loss of the player's hull reads this, not an id.
    #[serde(rename = "controlled")]
    pub controlled: bool,
}

/// Event kind fired when a ship is NEUTRALIZED (`onneutralized`): damage left
/// it with no working weapon and no working thruster, so it is out of the
/// fight even though its hull may be intact and the ship is still present in
/// the world. Distinct
/// from [`OnDestroyedEvent`]: a neutralized ship is not despawned. Carries
/// [`OnNeutralizedEventInfo`] naming the ship.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onneutralized")]
#[event_info(OnNeutralizedEventInfo)]
pub struct OnNeutralizedEvent;

/// Payload for [`OnNeutralizedEvent`]: the neutralized ship's scenario id and
/// type name (RON keys `id` / `type_name`), mirroring [`OnDestroyedEventInfo`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnNeutralizedEventInfo {
    /// Scenario id of the neutralized ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of the neutralized ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
}

/// Event kind fired when one entity enters another's area (`onenter`); carries
/// [`OnEnterEventInfo`].
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onenter")]
#[event_info(OnEnterEventInfo)]
pub struct OnEnterEvent;

/// Payload for [`OnEnterEvent`]: the area entity (`id`) and the entering entity
/// (`other_id` / `other_type_name`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnEnterEventInfo {
    /// Scenario id of the area entity.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the entering entity.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the entering entity.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// Event kind fired when one entity leaves another's area (`onexit`); carries
/// [`OnExitEventInfo`], the same shape as [`OnEnterEvent`].
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onexit")]
#[event_info(OnExitEventInfo)]
pub struct OnExitEvent;

/// Payload for [`OnExitEvent`]: the area entity (`id`) and the leaving entity
/// (`other_id` / `other_type_name`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnExitEventInfo {
    /// Scenario id of the area entity.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the leaving entity.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the leaving entity.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// The player started a GOTO maneuver, or gave a running one another target.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ongotostart")]
#[event_info(OnGotoCompleteEventInfo)]
pub struct OnGotoStartEvent;

/// The player's GOTO maneuver reached its target and came to rest.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ongotocomplete")]
#[event_info(OnGotoCompleteEventInfo)]
pub struct OnGotoCompleteEvent;

/// Payload for [`OnGotoStartEvent`] and [`OnGotoCompleteEvent`]: the destination (`id`) and player ship
/// (`other_id` / `other_type_name`). This matches lock and area pair events so
/// the ordinary entity-pair filter can address both sides.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnGotoCompleteEventInfo {
    /// Scenario id of the GOTO target.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the player ship.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the player ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// The player's STOP maneuver brought the ship to rest.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstopcomplete")]
#[event_info(OnStopCompleteEventInfo)]
pub struct OnStopCompleteEvent;

/// Payload for [`OnStopCompleteEvent`], [`OnAutopilotCanceledEvent`],
/// [`OnMiningMissedEvent`] and [`OnPointDefenseBlockedEvent`], naming the ship.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnStopCompleteEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of the ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
}

/// An ORBIT maneuver started around a well.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onorbitstart")]
#[event_info(OrbitEventInfo)]
pub struct OnOrbitStartEvent;

/// An ORBIT maneuver entered its stable station-keeping phase.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onorbitstable")]
#[event_info(OrbitEventInfo)]
pub struct OnOrbitStableEvent;

/// A ship completed one net revolution of its ORBIT ring around a well.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onorbitlap")]
#[event_info(OrbitEventInfo)]
pub struct OnOrbitLapEvent;

/// A stable ORBIT became unstable while its maneuver remained engaged.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onorbitunstable")]
#[event_info(OrbitEventInfo)]
pub struct OnOrbitUnstableEvent;

/// A surviving ship ended or switched its ORBIT maneuver.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onorbitend")]
#[event_info(OrbitEventInfo)]
pub struct OnOrbitEndEvent;

/// Shared payload for orbit lifecycle events: the well (`id`) and ship
/// (`other_id` / `other_type_name`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OrbitEventInfo {
    /// Scenario id of the orbited well.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the orbiting ship.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the orbiting ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// The player's TRAVEL lock (white, nav) landed on a scenario object.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ontravellockstart")]
#[event_info(LockEventInfo)]
pub struct OnTravelLockStartEvent;

/// The player's TRAVEL lock left a scenario object.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ontravellockend")]
#[event_info(LockEventInfo)]
pub struct OnTravelLockEndEvent;

/// The player's COMBAT lock (red) landed on a scenario object.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncombatlockstart")]
#[event_info(LockEventInfo)]
pub struct OnCombatLockStartEvent;

/// The player's COMBAT lock left a scenario object.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncombatlockend")]
#[event_info(LockEventInfo)]
pub struct OnCombatLockEndEvent;

/// Shared payload for lock lifecycle events: the locked target (`id`) and the
/// locking ship (`other_id` / `other_type_name`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct LockEventInfo {
    /// Scenario id of the locked target.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the locking ship.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the locking ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// Two hulls were clamped together by `DOCK` (`ondocked`).
///
/// The capture edge, not the sleeve art: the joint that holds the pair exists
/// when this fires, and the tubes are still reaching across the gap.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ondocked")]
#[event_info(DockingEventInfo)]
pub struct OnDockedEvent;

/// A docking connection was let go (`onundocked`), for ANY reason: either
/// pilot pressed `DOCK` again, or the pair lost a port or a ship.
///
/// One event for every ending, the way [`OnCinematicFinishedEvent`] is one
/// event for every way out of a scene: what a beat owes the pair back - the
/// objective, the next order, the clearance - is the same whichever way the
/// clamp came off. The pair is named in the roles it DOCKED in, so the two
/// events filter identically.
///
/// A pair that dies WHOLE - both hulls gone in the same breath - reports only
/// [`OnDestroyedEvent`], the same silence area exit and orbit end keep for a
/// despawned body. One hull dying is a release like any other: the survivor is
/// free, and it is told so.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onundocked")]
#[event_info(DockingEventInfo)]
pub struct OnUndockedEvent;

/// Shared payload for the docking lifecycle: the hull that was docked WITH
/// (`id` / `type_name`) and the ship that asked for the dock (`other_id` /
/// `other_type_name`).
///
/// The same passive-then-active shape as the area, orbit and lock payloads,
/// so one `Entity` filter addresses all of them. `DOCK` is a player verb, so
/// the asking ship is the player's and the other side is whatever it flew up
/// to. The subject's `type_name` tells a station from a ship: a dock with a
/// living station reads [`LIVING_STATION_TYPE_NAME`], with a dead one
/// [`DERELICT_STATION_TYPE_NAME`], with any other hull
/// [`SPACESHIP_TYPE_NAME`].
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct DockingEventInfo {
    /// Scenario id of the hull that was docked with.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of the hull that was docked with.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Scenario id of the ship that asked for the dock.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the ship that asked for the dock.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
}

/// Event kind fired every scenario tick (`onupdate`); carries
/// [`OnUpdateEventInfo`]. `nova_scenario` uses it to run per-frame triggers.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onupdate")]
#[event_info(OnUpdateEventInfo)]
pub struct OnUpdateEvent;

/// Payload for [`OnUpdateEvent`] - empty (the tick event carries no operands).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnUpdateEventInfo;

/// Which HELM order a ship was given.
///
/// The helm actions are one mutually exclusive family, so the kind is part of
/// an order's identity: a handler that waits for "the warship finished
/// turning" must not be woken by the move that preceded it. Authored in a
/// `ShipOrder` filter and carried in every ship-order payload, so it lives
/// here beside them rather than in either crate that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Reflect)]
pub enum ShipOrderKind {
    /// A `MoveShipTo` order: the ship flew to its mark and came to rest.
    Move,
    /// A `ForceAlign` order: the ship turned onto its bearing and settled.
    Align,
    /// A `StopShip` order: the ship killed its velocity.
    Stop,
    /// A `PatrolShip` order: the ship flew one loop of its authored route.
    Patrol,
    /// An `OrbitShip` order: the ship established a station-keeping orbit.
    Orbit,
    /// A dock order: the ship flew a free port onto a station's free port and
    /// the station captured it.
    Dock,
    /// A mine order: the ship flew beside a rock and holds a mining beam on
    /// it.
    Mine,
}

impl ShipOrderKind {
    /// The name this kind carries in a serialized event payload.
    ///
    /// A filter reads the payload as JSON, so it needs the variant's SERIALIZED
    /// name, and deriving it by hand at the read site is how the two drift
    /// apart. One function, and a test that holds it to what serde emits.
    pub fn as_str(self) -> &'static str {
        match self {
            ShipOrderKind::Move => "Move",
            ShipOrderKind::Align => "Align",
            ShipOrderKind::Stop => "Stop",
            ShipOrderKind::Patrol => "Patrol",
            ShipOrderKind::Orbit => "Orbit",
            ShipOrderKind::Dock => "Dock",
            ShipOrderKind::Mine => "Mine",
        }
    }
}

/// Event kind fired once when a ship completes a keyed HELM order
/// (`onshipordercomplete`) - arrival, alignment, stop, patrol loop or orbit
/// insertion.
///
/// The completion a scenario SEQUENCES on. A cinematic that fires a railgun
/// once the bore is on its target cannot use a guessed delay: the turn takes
/// as long as the hull's rotation authority says it takes.
///
/// Completion reports that the physical CONDITION was reached, not that the
/// behavior stopped: an alignment holds its bearing afterwards and an orbit
/// keeps station-keeping. Cancellation, replacement and failure each have
/// their own event, so a handler waiting on a completion never runs for an
/// order that did not finish.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onshipordercomplete")]
#[event_info(OnShipOrderCompleteEventInfo)]
pub struct OnShipOrderCompleteEvent;

/// Payload for [`OnShipOrderCompleteEvent`]: the completed order's authored
/// key (`order`) and kind (`kind`), plus the ship that completed it.
///
/// The ship keeps the well-known `id` / `type_name` names, so the ordinary
/// entity filter still matches on it. The order's own identity gets its own
/// two fields instead of riding on the entity id or the timer key: those name
/// other things, and a handler that confused them would fire on the wrong beat.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct OnShipOrderCompleteEventInfo {
    /// Authored key of the completed order.
    #[serde(rename = "order")]
    pub order: String,
    /// Scenario id of the ship that completed it.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Which helm order completed.
    #[serde(rename = "kind")]
    pub kind: ShipOrderKind,
}

impl Default for OnShipOrderCompleteEventInfo {
    fn default() -> Self {
        Self {
            order: String::new(),
            id: String::new(),
            type_name: String::new(),
            kind: ShipOrderKind::Move,
        }
    }
}

/// Event kind fired when autonomous AI takes the helm back from an installed
/// ship order (`onshiporderinterrupted`).
///
/// TRANSIENT, and the only ship-order event that is: the durable order stays
/// installed and its directive is kept whole, so the AI flies its own routine
/// and the order resumes from where it was. An interruption can happen many
/// times over one order's life, which is exactly why it is not cancellation -
/// a beat that retires its objective here would retire it for a fight the
/// ship is about to come back from.
///
/// Only an AI ship can produce this, and only one whose profile authorizes an
/// interruption. Without that authorization an order owns the helm until a
/// terminal outcome.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onshiporderinterrupted")]
#[event_info(OnShipOrderInterruptedEventInfo)]
pub struct OnShipOrderInterruptedEvent;

/// Payload for [`OnShipOrderInterruptedEvent`]. Same four fields, under the
/// same names, as every other ship-order payload: one `ShipOrder` filter
/// matches whichever of them a handler listens for.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct OnShipOrderInterruptedEventInfo {
    /// Authored key of the interrupted order.
    #[serde(rename = "order")]
    pub order: String,
    /// Scenario id of the ship that was flying it.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Which helm order was interrupted.
    #[serde(rename = "kind")]
    pub kind: ShipOrderKind,
}

impl Default for OnShipOrderInterruptedEventInfo {
    fn default() -> Self {
        Self {
            order: String::new(),
            id: String::new(),
            type_name: String::new(),
            kind: ShipOrderKind::Move,
        }
    }
}

/// Event kind fired when an interrupted ship order gets its helm back
/// (`onshiporderresumed`).
///
/// The other half of [`OnShipOrderInterruptedEvent`], and the reason the
/// directive is kept durable rather than living only in the autopilot: the
/// execution is rebuilt from what the order still says, so a half-flown move
/// carries on to the same mark instead of restarting somewhere else.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onshiporderresumed")]
#[event_info(OnShipOrderResumedEventInfo)]
pub struct OnShipOrderResumedEvent;

/// Payload for [`OnShipOrderResumedEvent`]; the same four fields as every
/// other ship-order payload.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct OnShipOrderResumedEventInfo {
    /// Authored key of the resumed order.
    #[serde(rename = "order")]
    pub order: String,
    /// Scenario id of the ship flying it again.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Which helm order resumed.
    #[serde(rename = "kind")]
    pub kind: ShipOrderKind,
}

impl Default for OnShipOrderResumedEventInfo {
    fn default() -> Self {
        Self {
            order: String::new(),
            id: String::new(),
            type_name: String::new(),
            kind: ShipOrderKind::Move,
        }
    }
}

/// Event kind fired when a ship order is retired on purpose and for good
/// (`onshipordercanceled`) - `ClearShipOrder`, or a replacement order taking
/// the helm.
///
/// TERMINAL, and the counterpart to interruption: nothing resumes. A beat
/// holding an objective open "until the tug finishes docking" retires it
/// here, because the tug never will.
///
/// An order that already reached a terminal outcome does not cancel a second
/// time - clearing a completed alignment reports nothing, because the
/// alignment did complete.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onshipordercanceled")]
#[event_info(OnShipOrderCanceledEventInfo)]
pub struct OnShipOrderCanceledEvent;

/// Payload for [`OnShipOrderCanceledEvent`]; the same four fields as every
/// other ship-order payload.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct OnShipOrderCanceledEventInfo {
    /// Authored key of the canceled order.
    #[serde(rename = "order")]
    pub order: String,
    /// Scenario id of the ship it was installed on.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Which helm order was canceled.
    #[serde(rename = "kind")]
    pub kind: ShipOrderKind,
}

impl Default for OnShipOrderCanceledEventInfo {
    fn default() -> Self {
        Self {
            order: String::new(),
            id: String::new(),
            type_name: String::new(),
            kind: ShipOrderKind::Move,
        }
    }
}

/// Event kind fired when an ACCEPTED ship order becomes impossible to
/// continue (`onshiporderfailed`).
///
/// TERMINAL. The order was installed and being flown, and then the world took
/// something away it needed: the well an orbit was inserting into stopped
/// existing, or the hull lost the flight computer or the engines the maneuver
/// runs on. The difference from cancellation is who decided - a scenario
/// cancels, the world fails.
///
/// An order REFUSED at issue time (no such ship, a player-driven one, an
/// empty patrol route) was never accepted and reports nothing here; that is a
/// lint error and a runtime log, not a scenario event. There is deliberately
/// no reason code yet: the executor logs the detailed cause, and a scenario
/// that must branch on which failure happened would need reasons this engine
/// cannot yet enumerate honestly.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onshiporderfailed")]
#[event_info(OnShipOrderFailedEventInfo)]
pub struct OnShipOrderFailedEvent;

/// Payload for [`OnShipOrderFailedEvent`]; the same four fields as every
/// other ship-order payload.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct OnShipOrderFailedEventInfo {
    /// Authored key of the failed order.
    #[serde(rename = "order")]
    pub order: String,
    /// Scenario id of the ship that could not finish it.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Which helm order failed.
    #[serde(rename = "kind")]
    pub kind: ShipOrderKind,
}

impl Default for OnShipOrderFailedEventInfo {
    fn default() -> Self {
        Self {
            order: String::new(),
            id: String::new(),
            type_name: String::new(),
            kind: ShipOrderKind::Move,
        }
    }
}

#[cfg(test)]
mod ship_order_tests {
    use super::*;

    /// [`ShipOrderKind::as_str`] is what a scenario filter compares against a
    /// serialized payload, so it must be exactly what serde writes there. A
    /// silent divergence would make every `kind`-filtered handler stop
    /// matching, with nothing logged.
    #[test]
    fn the_order_kind_name_is_the_one_serde_writes() {
        for kind in [
            ShipOrderKind::Move,
            ShipOrderKind::Align,
            ShipOrderKind::Stop,
            ShipOrderKind::Patrol,
            ShipOrderKind::Orbit,
            ShipOrderKind::Dock,
            ShipOrderKind::Mine,
        ] {
            let serialized = serde_json::to_value(kind).expect("a unit variant serializes");
            assert_eq!(
                serialized.as_str(),
                Some(kind.as_str()),
                "as_str must match the serialized form of {kind:?}"
            );
        }
    }

    /// The completion payload names the ship with the WELL-KNOWN entity keys
    /// and the order with its own two, so the ordinary entity filter still
    /// matches the ship while order identity never rides on an entity id.
    #[test]
    fn the_completion_payload_keeps_order_identity_off_the_entity_keys() {
        let info = OnShipOrderCompleteEventInfo {
            order: "warship_bore".to_string(),
            id: "warship".to_string(),
            type_name: SPACESHIP_TYPE_NAME.to_string(),
            kind: ShipOrderKind::Align,
        };
        let value = serde_json::to_value(&info).expect("the payload serializes");

        assert_eq!(
            value.get(ENTITY_ID_COMPONENT_NAME).and_then(|v| v.as_str()),
            Some("warship"),
            "the ship is reachable through the ordinary entity filter"
        );
        assert_eq!(
            value.get(SHIP_ORDER_FIELD_NAME).and_then(|v| v.as_str()),
            Some("warship_bore"),
            "the order key has its own field"
        );
        assert_eq!(
            value
                .get(SHIP_ORDER_KIND_FIELD_NAME)
                .and_then(|v| v.as_str()),
            Some("Align"),
            "and so does the kind"
        );
        assert!(
            value.get(TIMER_KEY_FIELD_NAME).is_none(),
            "the order key does not masquerade as a timer key"
        );
    }
}

/// Field name for the item design id an inventory event moved.
pub const ITEM_FIELD_NAME: &str = "item";
/// Field name for the unit count an inventory event moved.
pub const ITEM_COUNT_FIELD_NAME: &str = "count";
/// Field name for the canister runtime id a pickup or jettison names.
pub const CANISTER_FIELD_NAME: &str = "canister";
/// Field name for the [`ItemTradeType`] of a completed trade.
pub const TRADE_FIELD_NAME: &str = "trade";
/// Field name for the credits a trade moved.
pub const PRICE_FIELD_NAME: &str = "price_cr";
/// Field name for a ship's balance before a credits change.
pub const PREVIOUS_CREDITS_FIELD_NAME: &str = "previous_cr";
/// Field name for a ship's balance after a credits change.
pub const CURRENT_CREDITS_FIELD_NAME: &str = "current_cr";
/// Field name for the signed credits change.
pub const DELTA_CREDITS_FIELD_NAME: &str = "delta_cr";
/// Field name for the [`CreditChangeCauseType`] of a credits change.
pub const CREDIT_CAUSE_FIELD_NAME: &str = "cause";
/// Field name for the pane section code a repair named.
pub const SECTION_FIELD_NAME: &str = "section";
/// Field name for the kind of job a job event names: `Delivery`, `Salvage`,
/// `Escort`, `Distress`, `Bounty` or `Supply`.
pub const JOB_KIND_FIELD_NAME: &str = "kind";
/// Field name for the scenario id of the station that posted a job event's
/// job.
pub const JOB_STATION_FIELD_NAME: &str = "station";
/// Field name for the reward a job event's job pays at its hand-in.
pub const JOB_REWARD_FIELD_NAME: &str = "reward_cr";
/// Field name for the authored key of a job event's job: empty for a job a
/// board generated.
pub const JOB_POST_KEY_FIELD_NAME: &str = "post_key";
/// Field name for the [`JobDropCauseType`] of a dropped job.
pub const JOB_DROP_CAUSE_FIELD_NAME: &str = "cause";
/// Field name for the id text of the civilization a relation event names.
pub const RELATION_CIVILIZATION_FIELD_NAME: &str = "civilization";
/// Field name for the relation a relation event's civilization held before.
pub const RELATION_FROM_FIELD_NAME: &str = "from";
/// Field name for the relation a relation event's civilization holds after.
pub const RELATION_TO_FIELD_NAME: &str = "to";
/// Field name for the slug of the sector a sector event's observer entered.
pub const SECTOR_FIELD_NAME: &str = "sector";
/// Field name for the slug of the sector a sector event's observer left.
pub const SECTOR_FROM_FIELD_NAME: &str = "from";
/// Field name for the RON name of the action a refusal event names.
pub const REFUSED_ACTION_FIELD_NAME: &str = "action";
/// Field name for the reason a refusal event's action was refused.
pub const REFUSAL_REASON_FIELD_NAME: &str = "reason";

/// Which way a trade with a docked trader moves items and credits.
///
/// Authored in an `OnTraded` handler's expression and carried in the trade
/// payload, so it lives here beside the payload rather than in the gameplay
/// rule that plans the trade or the pane that applies it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Reflect,
)]
pub enum ItemTradeType {
    /// Items from the trader into the player ship, paid at the item's ask.
    Buy,
    /// Items from the player ship into the trader, paid at the item's bid.
    Sell,
}

impl ItemTradeType {
    /// The name this direction carries in a serialized event payload; held to
    /// what serde writes by a test, for the same reason as
    /// [`ShipOrderKind::as_str`].
    pub fn as_str(self) -> &'static str {
        match self {
            ItemTradeType::Buy => "Buy",
            ItemTradeType::Sell => "Sell",
        }
    }
}

/// Why a ship's credits balance moved.
///
/// Every writer of a balance after spawn names its cause here, so a handler
/// can tell a sale from a looted strongbox without reading the sign.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Reflect,
)]
pub enum CreditChangeCauseType {
    /// A Buy or Sell with a docked trader moved the credits.
    Trade,
    /// A Take emptied a docked derelict's strongbox.
    Take,
    /// A rebuild at a docked station paid for a section's recipe.
    Rebuild,
    /// An add at a docked station paid for the new section's recipe.
    Add,
    /// One shift of a station worker hired as an escort: its job fee, paid
    /// by the player to no one.
    EscortHire,
    /// A station bought from its civilization while docked: its price.
    StationBuy,
    /// A job handed in at a docked station: its reward.
    JobReward,
    /// A paid replacement of an unheld job offer at its issuing station:
    /// the fee moves from the player to the station.
    JobRefresh,
    /// A ceasefire bought from a civilization that stood Enemy to the
    /// player: its price, paid by the player to no one.
    Ceasefire,
    /// A station-mode craft step's batch finished at a docked station and
    /// paid its fee: it moves from the ship to the station.
    Craft,
    /// An armed `credits <target> add` or `set` command wrote the balance.
    Cheat,
    /// A scenario's `GrantCredits` action granted or charged the credits.
    Scenario,
    /// An answered SOS rescue call took its bill: the fee and the recipes of
    /// the sections it rebuilt, down to zero at most.
    Rescue,
    /// A role goal step handed in from the Jobs pane: its reward. The
    /// credits come from no station.
    GoalReward,
    /// The player moved credits between two ships of its own.
    Transfer,
}

impl CreditChangeCauseType {
    /// The name this cause carries in a serialized event payload.
    pub fn as_str(self) -> &'static str {
        match self {
            CreditChangeCauseType::Trade => "Trade",
            CreditChangeCauseType::Take => "Take",
            CreditChangeCauseType::Rebuild => "Rebuild",
            CreditChangeCauseType::Add => "Add",
            CreditChangeCauseType::EscortHire => "EscortHire",
            CreditChangeCauseType::StationBuy => "StationBuy",
            CreditChangeCauseType::JobReward => "JobReward",
            CreditChangeCauseType::JobRefresh => "JobRefresh",
            CreditChangeCauseType::Ceasefire => "Ceasefire",
            CreditChangeCauseType::Craft => "Craft",
            CreditChangeCauseType::Cheat => "Cheat",
            CreditChangeCauseType::Scenario => "Scenario",
            CreditChangeCauseType::Rescue => "Rescue",
            CreditChangeCauseType::GoalReward => "GoalReward",
            CreditChangeCauseType::Transfer => "Transfer",
        }
    }
}

/// A mining beam pulse carved ore off an asteroid (`onmined`).
///
/// One event per pulse that flips at least one corner: the pulse is the
/// irrevocable mutation, and the canister it later ejects is a drop that
/// `onpickedup` already reports. A pulse that only warms the beam or hits a
/// barren rock fires nothing. It carries no `item`: the yield is the cargo
/// the rock's `OnAsteroidMined` tables roll, not one ore.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onmined")]
#[event_info(MinedEventInfo)]
pub struct OnMinedEvent;

/// Payload for [`OnMinedEvent`]: the asteroid that lost ore (`id`) and the
/// ship whose beam took it (`other_id` / `other_type_name`), with the
/// corners carved and the `.nova` asteroid whose engine handlers paid them.
///
/// Passive subject first, the way the docking payload names the ship docked
/// WITH first: a handler that watches one rock filters on `id`, one that
/// watches the miner filters on `other_id`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct MinedEventInfo {
    /// Scenario id of the asteroid that lost ore.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the mining ship.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the mining ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
    /// Always absent: a pulse pays rolled cargo, not one ore item, so a
    /// filter on `item` fails closed.
    #[serde(rename = "item", skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    /// Corners the pulse flipped. Each rolls the rock's cargo tables once.
    #[serde(rename = "count")]
    pub count: u32,
    /// The rock's `.nova` asteroid design, which its `OnAsteroidMined` engine
    /// handlers matched. Present on every pulse.
    #[serde(rename = "asteroid", skip_serializing_if = "Option::is_none")]
    pub asteroid: Option<String>,
}

/// Names both optional fields: the scenario lint lists the fields an
/// `OnMined` expression may read off a default payload, and a pulse can carry
/// either.
impl Default for MinedEventInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            other_id: String::new(),
            other_type_name: String::new(),
            item: Some(String::new()),
            count: 0,
            asteroid: Some(String::new()),
        }
    }
}

/// A cargo intake took whole items from a canister into a ship's hold
/// (`onpickedup`).
///
/// One event per item stack taken, in the tick of the take; a take of two
/// stacks reports twice with the same `canister` id. A take that the hold's
/// free mass cuts short reports only what it took, and the rest stays in the
/// same canister under the same id until a later take reports it.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onpickedup")]
#[event_info(CargoEventInfo)]
pub struct OnPickedUpEvent;

/// A ship dropped a canister out of its hold (`onjettisoned`).
///
/// Fires from the intake that ejects the canister, not from the pane that
/// asked for it, so a queued jettison that never leaves the hull (the intake
/// is disabled or destroyed) reports nothing. One event per stack, like
/// [`OnPickedUpEvent`].
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onjettisoned")]
#[event_info(CargoEventInfo)]
pub struct OnJettisonedEvent;

/// Shared payload for pickup and jettison: the ship whose hold changed (`id`
/// / `type_name`), the canister's runtime id, and one item stack.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct CargoEventInfo {
    /// Scenario id of the ship whose hold changed.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Runtime id of the canister that was taken or dropped.
    #[serde(rename = "canister")]
    pub canister: u64,
    /// Item design id of the stack.
    #[serde(rename = "item")]
    pub item: String,
    /// Units in the stack.
    #[serde(rename = "count")]
    pub count: u32,
}

/// A Buy or Sell with a docked trader moved items and credits (`ontraded`).
///
/// One event per confirmed trade. The two balance moves it causes each raise
/// their own [`OnCreditsChangedEvent`].
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ontraded")]
#[event_info(TradedEventInfo)]
pub struct OnTradedEvent;

/// Payload for [`OnTradedEvent`]: the trader (`id`) and the ship that traded
/// with it (`other_id` / `other_type_name`), the direction, the item, the
/// count and the credits that changed hands.
///
/// The trader is the passive subject, as the docked-with ship is in
/// [`DockingEventInfo`]: a trade is a player verb against the hull it docked
/// to, so a handler that watches one shop filters on `id`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct TradedEventInfo {
    /// Scenario id of the trader.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the ship that traded.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the ship that traded.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
    /// Which way the items moved, seen from the trading ship.
    #[serde(rename = "trade")]
    pub trade: ItemTradeType,
    /// Item design id that moved.
    #[serde(rename = "item")]
    pub item: String,
    /// Units that moved.
    #[serde(rename = "count")]
    pub count: u32,
    /// Credits the buyer paid the seller.
    #[serde(rename = "price_cr")]
    pub price_cr: u32,
}

impl Default for TradedEventInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            other_id: String::new(),
            other_type_name: String::new(),
            trade: ItemTradeType::Buy,
            item: String::new(),
            count: 0,
            price_cr: 0,
        }
    }
}

/// A ship's credits balance moved (`oncreditschanged`).
///
/// One event per ship whose balance changed, from the one writer every
/// balance change goes through; a trade therefore raises two, one per party,
/// and a handler picks its side with an `Entity` filter on `id`. A write that
/// leaves the balance where it was raises nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncreditschanged")]
#[event_info(CreditsChangedEventInfo)]
pub struct OnCreditsChangedEvent;

/// Payload for [`OnCreditsChangedEvent`]: the ship (`id` / `type_name`), its
/// balance before and after, the signed difference, and the cause.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Reflect)]
pub struct CreditsChangedEventInfo {
    /// Scenario id of the ship whose balance moved; empty for a parked hull,
    /// which has none, that a scenario grant paid.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Balance before the change.
    #[serde(rename = "previous_cr")]
    pub previous_cr: u32,
    /// Balance after the change.
    #[serde(rename = "current_cr")]
    pub current_cr: u32,
    /// `current_cr - previous_cr`, negative when the ship paid.
    #[serde(rename = "delta_cr")]
    pub delta_cr: i64,
    /// Why the balance moved.
    #[serde(rename = "cause")]
    pub cause: CreditChangeCauseType,
}

impl CreditsChangedEventInfo {
    /// The signed difference a balance move carries; widened so a full-range
    /// drop from `u32::MAX` to zero still fits.
    pub fn delta(previous_cr: u32, current_cr: u32) -> i64 {
        i64::from(current_cr) - i64::from(previous_cr)
    }
}

impl Default for CreditsChangedEventInfo {
    fn default() -> Self {
        Self {
            id: String::new(),
            type_name: String::new(),
            previous_cr: 0,
            current_cr: 0,
            delta_cr: 0,
            cause: CreditChangeCauseType::Trade,
        }
    }
}

/// A ship used one consumable item and its effect started (`onitemused`).
///
/// One event per use that passed its checks and took the item. A refused use
/// takes nothing and fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onitemused")]
#[event_info(ItemUsedEventInfo)]
pub struct OnItemUsedEvent;

/// Payload for [`OnItemUsedEvent`]: the ship that used the item (`id` /
/// `type_name`) and the item design id.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct ItemUsedEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Item design id of the used item.
    #[serde(rename = "item")]
    pub item: String,
}

/// A Hull pane repair job fitted hull plates on a section (`onrepaired`).
///
/// One event when the job ends, stops or is cancelled, if it fitted at least
/// one plate, naming every plate it fitted. A repair the rule refuses (no
/// plates, a full section) starts no job and fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onrepaired")]
#[event_info(RepairedEventInfo)]
pub struct OnRepairedEvent;

/// Payload for [`OnRepairedEvent`]: the ship (`id` / `type_name`), the pane
/// code of the repaired section, the plate item and the plates spent.
///
/// The section is named by its pane code (`HULL-3`) rather than its design
/// id: the code is what the player read when they ordered the repair, and a
/// hull carries the same design id on several sections.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct RepairedEventInfo {
    /// Scenario id of the repaired ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Pane section code of the repaired section.
    #[serde(rename = "section")]
    pub section: String,
    /// Item design id of the plate the repair spent.
    #[serde(rename = "item")]
    pub item: String,
    /// Plates the repair job fitted.
    #[serde(rename = "count")]
    pub count: u32,
}

/// A Hull pane rebuild at a docked station, or an answered SOS rescue, put a
/// lost section back (`onrebuilt`).
///
/// One event per rebuild the rule allows; a refused rebuild fires nothing.
/// The credits a station rebuild paid also raise one `OnCreditsChanged` per
/// party.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onrebuilt")]
#[event_info(RebuiltEventInfo)]
pub struct OnRebuiltEvent;

/// Payload for [`OnRebuiltEvent`]: the ship (`id` / `type_name`), the pane
/// code of the rebuilt section, every part the recipe spent and the credits
/// the ship paid the station.
///
/// The section is named by its pane code (`PDC-1`), as a repair names it. A
/// lost section keeps its code within a session, so a station rebuild names
/// the code the pane showed for it. An SOS rescue names the code its call stored, which a
/// Load between the call and its answer can leave behind the pane's.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct RebuiltEventInfo {
    /// Scenario id of the rebuilt ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Pane section code of the rebuilt section.
    #[serde(rename = "section")]
    pub section: String,
    /// Every part the recipe spent, as a count per item design id, from the
    /// hold and bought together.
    #[serde(rename = "parts")]
    pub parts: std::collections::BTreeMap<String, u32>,
    /// Credits the ship paid: the recipe's work plus the bought parts at ask
    /// at a station, or the section's share of a rescue charge.
    #[serde(rename = "price_cr")]
    pub price_cr: u32,
}

/// A Hull pane add at a docked station mounted a new section at a free
/// socket of a live section (`onadded`).
///
/// One event per add the rule allows; a refused add fires nothing. The
/// credits it paid also raise one `OnCreditsChanged` per party.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onadded")]
#[event_info(AddedEventInfo)]
pub struct OnAddedEvent;

/// Payload for [`OnAddedEvent`]: the ship (`id` / `type_name`), the pane
/// code the new section takes, the section prototype added, the pane code
/// and socket id it was mounted at, every part the recipe spent and the
/// credits the ship paid the station.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct AddedEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Pane section code the new section takes.
    #[serde(rename = "section")]
    pub section: String,
    /// The section prototype id added.
    #[serde(rename = "part")]
    pub part: String,
    /// Pane section code of the section the part was mounted on.
    #[serde(rename = "at")]
    pub at: String,
    /// The socket id of that section the part mates.
    #[serde(rename = "point")]
    pub point: String,
    /// Every part the recipe spent, as a count per item design id, from the
    /// hold and bought together.
    #[serde(rename = "parts")]
    pub parts: std::collections::BTreeMap<String, u32>,
    /// Credits the ship paid: the recipe's work plus the bought parts at ask.
    #[serde(rename = "price_cr")]
    pub price_cr: u32,
}

/// The player paid one shift of a station worker hired as an escort
/// (`onescorthired`): the Ships pane hire, or the renewal when a shift
/// ends.
///
/// One event per paid shift; a refused hire fires nothing. The fee also
/// raises one `OnCreditsChanged` on the player's ship.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onescorthired")]
#[event_info(EscortHiredEventInfo)]
pub struct OnEscortHiredEvent;

/// Payload for [`OnEscortHiredEvent`]: the hiring ship (`id` / `type_name`),
/// the escort's scenario id, the catalogue name of its hull and its price.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct EscortHiredEventInfo {
    /// Scenario id of the hiring ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Scenario id of the hired escort.
    #[serde(rename = "escort")]
    pub escort: String,
    /// The catalogue name of the escort's hull.
    #[serde(rename = "hull")]
    pub hull: String,
    /// The shift's job fee: the hull's price times the station economy's
    /// fee share.
    #[serde(rename = "price_cr")]
    pub price_cr: u32,
}

/// The Jobs pane moved a board offer into the player's held jobs
/// (`onjobaccepted`).
///
/// One event per accept the rule allows; a refused accept fires nothing, and
/// neither does a job restored by a Load.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onjobaccepted")]
#[event_info(JobEventInfo)]
pub struct OnJobAcceptedEvent;

/// A held job is ready and waits for its hand-in (`onjobdone`).
///
/// A located job fires it the moment the open world marks its work done. A
/// procurement or a recovery fires it each time the player's hold comes to
/// carry its goods, so again after they left. A job that a Load restores
/// ready fires none.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onjobdone")]
#[event_info(JobEventInfo)]
pub struct OnJobDoneEvent;

/// The Jobs pane handed a held job in at its posting station and the reward
/// was paid (`onjobhandedin`).
///
/// One event per hand-in the rule allows; a refused hand-in fires nothing,
/// and neither does a completed job restored by a Load.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onjobhandedin")]
#[event_info(JobHandedInEventInfo)]
pub struct OnJobHandedInEvent;

/// A held job ended with no hand-in (`onjobdropped`).
///
/// One event per job the world took ([`JobDropCauseType::Lost`]) or the
/// player dropped from the Jobs pane ([`JobDropCauseType::Abandoned`]). A
/// dropped job restored by a Load fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onjobdropped")]
#[event_info(JobDroppedEventInfo)]
pub struct OnJobDroppedEvent;

/// The current step of the player's role goal is met and waits for its
/// hand-in in the Jobs pane (`ongoalstepdone`).
///
/// One event per step, the frame its line turns met while it is the current
/// step, or the frame it becomes the current step already met. A Load, a
/// New Game and the first frame a goal is read fire none.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ongoalstepdone")]
#[event_info(GoalStepEventInfo)]
pub struct OnGoalStepDoneEvent;

/// The Jobs pane handed a met role goal step in and its reward was paid
/// (`ongoalstephandedin`).
///
/// One event per hand-in the rule allows; a refused hand-in fires nothing,
/// and neither does a paid step restored by a Load.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ongoalstephandedin")]
#[event_info(GoalStepEventInfo)]
pub struct OnGoalStepHandedInEvent;

/// Payload for [`OnGoalStepDoneEvent`] and [`OnGoalStepHandedInEvent`]: the
/// step and its reward.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct GoalStepEventInfo {
    /// The step's number in the chain, 1 for the first, as `GOAL-1` names
    /// it.
    #[serde(rename = "step")]
    pub step: u32,
    /// The credits the step's hand-in pays.
    #[serde(rename = "reward_cr")]
    pub reward_cr: u32,
}

/// Payload for [`OnJobAcceptedEvent`] and [`OnJobDoneEvent`]: the job.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct JobEventInfo {
    /// The job's id, `<station id>#<slot>.<posting>` for a slot job,
    /// `<station id>#<visit id>.<index>` for a visit posting or
    /// `<station id>#<key>` for a scenario posting. A job a hull offered in
    /// space fires no job event.
    #[serde(rename = "id")]
    pub id: String,
    /// The kind of job: `Delivery`, `Salvage`, `Escort`, `Distress`,
    /// `Bounty` or `Supply`.
    #[serde(rename = "kind")]
    pub kind: String,
    /// Scenario id of the station that posted the job: the part of `id`
    /// before `#`.
    #[serde(rename = "station")]
    pub station: String,
    /// The reward the hand-in pays, in credits.
    #[serde(rename = "reward_cr")]
    pub reward_cr: u32,
    /// The job's authored key. Empty for a job a board generated, which is
    /// every job today.
    #[serde(rename = "post_key")]
    pub post_key: String,
}

/// Why a held job ended with no hand-in.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, Reflect,
)]
pub enum JobDropCauseType {
    /// The world took the job: its poster was neutralized or destroyed, or
    /// before the job was done its hauler, wreck or caller was, or its
    /// hauler's leg order failed.
    Lost,
    /// The player dropped the job from the Jobs pane.
    Abandoned,
}

impl JobDropCauseType {
    /// The name this cause carries in a serialized event payload.
    pub fn as_str(self) -> &'static str {
        match self {
            JobDropCauseType::Lost => "Lost",
            JobDropCauseType::Abandoned => "Abandoned",
        }
    }
}

/// Payload for [`OnJobDroppedEvent`]: the job's [`JobEventInfo`] fields and
/// the cause.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Reflect)]
pub struct JobDroppedEventInfo {
    /// The job's id; see [`JobEventInfo::id`].
    #[serde(rename = "id")]
    pub id: String,
    /// The kind of job; see [`JobEventInfo::kind`].
    #[serde(rename = "kind")]
    pub kind: String,
    /// Scenario id of the station that posted the job; see
    /// [`JobEventInfo::station`].
    #[serde(rename = "station")]
    pub station: String,
    /// The reward the hand-in would have paid, in credits.
    #[serde(rename = "reward_cr")]
    pub reward_cr: u32,
    /// The job's authored key; see [`JobEventInfo::post_key`].
    #[serde(rename = "post_key")]
    pub post_key: String,
    /// Why the job ended.
    #[serde(rename = "cause")]
    pub cause: JobDropCauseType,
}

impl JobDroppedEventInfo {
    /// The payload for `job` dropped for `cause`.
    pub fn new(job: JobEventInfo, cause: JobDropCauseType) -> Self {
        Self {
            id: job.id,
            kind: job.kind,
            station: job.station,
            reward_cr: job.reward_cr,
            post_key: job.post_key,
            cause,
        }
    }
}

impl Default for JobDroppedEventInfo {
    fn default() -> Self {
        Self::new(JobEventInfo::default(), JobDropCauseType::Lost)
    }
}

/// Payload for [`OnJobHandedInEvent`]: the job's [`JobEventInfo`] fields and
/// the hull the reward was paid to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct JobHandedInEventInfo {
    /// The job's id; see [`JobEventInfo::id`].
    #[serde(rename = "id")]
    pub id: String,
    /// The kind of job; see [`JobEventInfo::kind`].
    #[serde(rename = "kind")]
    pub kind: String,
    /// Scenario id of the station that posted the job; see
    /// [`JobEventInfo::station`].
    #[serde(rename = "station")]
    pub station: String,
    /// The reward the hand-in paid, in credits.
    #[serde(rename = "reward_cr")]
    pub reward_cr: u32,
    /// The job's authored key; see [`JobEventInfo::post_key`].
    #[serde(rename = "post_key")]
    pub post_key: String,
    /// Scenario id of the hull the reward was paid to: the hull the player
    /// controlled at the hand-in, whatever the player controls later. Empty
    /// for a hull with no id. A handler pays that hull itself with the
    /// `$other_id` binding, which the raiser binds to the entity.
    #[serde(rename = "other_id")]
    pub other_id: String,
}

impl JobHandedInEventInfo {
    /// The payload for `job` handed in by the hull `other_id`.
    pub fn new(job: JobEventInfo, other_id: String) -> Self {
        Self {
            id: job.id,
            kind: job.kind,
            station: job.station,
            reward_cr: job.reward_cr,
            post_key: job.post_key,
            other_id,
        }
    }
}

/// A civilization's table relation toward the player moved one step
/// (`onrelationchanged`).
///
/// One event per step: an offence's, each neighbour's it reached, a
/// merit's, the decay's and a bought ceasefire's. A provocation moves no table
/// relation and fires nothing, and neither does a Load.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onrelationchanged")]
#[event_info(RelationChangedEventInfo)]
pub struct OnRelationChangedEvent;

/// Payload for [`OnRelationChangedEvent`]: the civilization and the step.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct RelationChangedEventInfo {
    /// The civilization's id text, `civ_<x>_<y>_<z>@<seed>`, a negative
    /// index written `n<abs>`.
    #[serde(rename = "civilization")]
    pub civilization: String,
    /// The relation before the step: `Ally`, `Neutral` or `Enemy`.
    #[serde(rename = "from")]
    pub from: String,
    /// The relation after the step: `Ally`, `Neutral` or `Enemy`.
    #[serde(rename = "to")]
    pub to: String,
}

/// The open world's observer left one sector for another while the world
/// stayed armed (`onsectorentered`).
///
/// One event per cell change. The cell the observer stands in on the frame
/// a world is armed is where that world starts and fires nothing: a New
/// Game, a Load and a Retry.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onsectorentered")]
#[event_info(SectorEnteredEventInfo)]
pub struct OnSectorEnteredEvent;

/// Payload for [`OnSectorEnteredEvent`]: the sector entered and the one
/// left.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct SectorEnteredEventInfo {
    /// The entered sector's slug ([`generated::SectorCoord::slug`]).
    #[serde(rename = "sector")]
    pub sector: String,
    /// The entered sector's index along +X.
    #[serde(rename = "x")]
    pub x: i32,
    /// The entered sector's index along +Y.
    #[serde(rename = "y")]
    pub y: i32,
    /// The entered sector's index along +Z.
    #[serde(rename = "z")]
    pub z: i32,
    /// The slug of the sector left.
    #[serde(rename = "from")]
    pub from: String,
}

impl SectorEnteredEventInfo {
    /// The payload for a crossing from `from` into `to`.
    pub fn new(from: generated::SectorCoord, to: generated::SectorCoord) -> Self {
        Self {
            sector: to.slug(),
            x: to.x,
            y: to.y,
            z: to.z,
            from: from.slug(),
        }
    }
}

/// The player opened the interface from flight (`oninterfaceopened`).
///
/// One event per change from flight into the interface. A return to the
/// interface from a modal opened over it is not an open and fires nothing,
/// and neither does a Load.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oninterfaceopened")]
#[event_info(OnInterfaceOpenedEventInfo)]
pub struct OnInterfaceOpenedEvent;

/// Payload for [`OnInterfaceOpenedEvent`] - empty (an open carries no
/// operands).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OnInterfaceOpenedEventInfo;

/// A scenario action refused to run at run time and changed nothing
/// (`onactionrefused`).
///
/// One event per refused action. A refusal lint can see is a lint error
/// instead and never reaches a running scenario.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onactionrefused")]
#[event_info(ActionRefusedEventInfo)]
pub struct OnActionRefusedEvent;

/// Payload for [`OnActionRefusedEvent`]: the action, its target and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct ActionRefusedEventInfo {
    /// The action's RON name, such as `GrantCredits`.
    #[serde(rename = "action")]
    pub action: String,
    /// The id the action targeted.
    #[serde(rename = "id")]
    pub id: String,
    /// A stable snake_case reason, such as `insufficient_credits`.
    #[serde(rename = "reason")]
    pub reason: String,
}

/// A Hull pane buy at a docked station made the station the player's
/// (`onstationbought`).
///
/// One event per buy the rule allows; a refused buy fires nothing. The
/// credits it moved also raise one `OnCreditsChanged` on the buying ship;
/// the station's balance does not move, since the price goes to its
/// civilization.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstationbought")]
#[event_info(StationBoughtEventInfo)]
pub struct OnStationBoughtEvent;

/// Payload for [`OnStationBoughtEvent`]: the buying ship (`id` /
/// `type_name`), the station's scenario id and the price.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct StationBoughtEventInfo {
    /// Scenario id of the buying ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Scenario id of the bought station.
    #[serde(rename = "station")]
    pub station: String,
    /// The price: the station's worth at ask times the ownership factor.
    #[serde(rename = "price_cr")]
    pub price_cr: u32,
}

/// An Inventory pane strip took one section off the docked lootable partner and
/// put its parts in the ship's hold, or a Hull pane delete took one section
/// off the ship itself while docked at a station that refits (`onstripped`).
///
/// One event per section a whole-hull strip takes, the berth port last, and
/// one per delete, whose `hull` is the ship's own id; a refused strip or
/// delete, a section held by a full hold and an undock fire nothing. No
/// credits move.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstripped")]
#[event_info(StrippedEventInfo)]
pub struct OnStrippedEvent;

/// Payload for [`OnStrippedEvent`]: the ship that stripped (`id` /
/// `type_name`), the stripped hull's scenario id, the pane code of the
/// section it lost and every part the strip put in the hold.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct StrippedEventInfo {
    /// Scenario id of the ship that stripped.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Scenario id of the stripped hull: the docked partner, or for a delete
    /// the ship itself.
    #[serde(rename = "hull")]
    pub hull: String,
    /// Pane section code of the stripped section on that hull.
    #[serde(rename = "section")]
    pub section: String,
    /// Every part the strip put in the hold, as a count per item design id.
    #[serde(rename = "parts")]
    pub parts: std::collections::BTreeMap<String, u32>,
}

/// A Store at a docked station moved items from the ship's hold into the
/// station's storage (`onstored`).
///
/// One event per confirmed Store; a refused one fires nothing. No credits
/// move, so no [`OnCreditsChangedEvent`] follows.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstored")]
#[event_info(StorageEventInfo)]
pub struct OnStoredEvent;

/// A Withdraw at a docked station moved items from the station's storage
/// into the ship's hold (`onwithdrawn`); a Take all or a Strip at a dead
/// station fires it once per stored stack it takes.
///
/// One event per confirmed Withdraw or taken stack; a refused one fires
/// nothing. No credits move.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onwithdrawn")]
#[event_info(StorageEventInfo)]
pub struct OnWithdrawnEvent;

/// Payload for [`OnStoredEvent`] and [`OnWithdrawnEvent`]: the station
/// (`id`), the ship that stored or withdrew (`other_id` /
/// `other_type_name`), the item and the count.
///
/// The station is the passive subject, as the trader is in
/// [`TradedEventInfo`], so a handler that watches one station filters on
/// `id`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct StorageEventInfo {
    /// Scenario id of the station.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the ship that stored or withdrew.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of that ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
    /// Item design id that moved.
    #[serde(rename = "item")]
    pub item: String,
    /// Units that moved.
    #[serde(rename = "count")]
    pub count: u32,
}

/// The player's MATCH reached the velocity of its target (`onmatchcomplete`).
///
/// Only a match that completes reports: a cancelled one, a lost target and an
/// empty RCS magazine fire nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onmatchcomplete")]
#[event_info(OnGotoCompleteEventInfo)]
pub struct OnMatchCompleteEvent;

/// A pulse of a ship's mining beam met no asteroid in its reach
/// (`onminingmissed`).
///
/// One event per missed pulse, so a held beam that points at nothing repeats
/// it.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onminingmissed")]
#[event_info(OnStopCompleteEventInfo)]
pub struct OnMiningMissedEvent;

/// The turrets that defend a ship on their own cannot aim at the torpedo that
/// arrives first (`onpointdefenseblocked`).
///
/// Once per block: it repeats only after the turrets could aim again or no
/// torpedo came at it.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onpointdefenseblocked")]
#[event_info(OnStopCompleteEventInfo)]
pub struct OnPointDefenseBlockedEvent;

/// The player's autopilot ended before its maneuver was complete
/// (`onautopilotcanceled`).
///
/// The player canceled it or flew by hand, or the maneuver could not go on.
/// A completed maneuver and a change to another maneuver fire nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onautopilotcanceled")]
#[event_info(OnStopCompleteEventInfo)]
pub struct OnAutopilotCanceledEvent;

/// The player took the helm of a docked pair (`onhelmtaken`).
///
/// A dock with a derelict gives the player the helm at capture, so it reports
/// then too. `id` is the hull the player now moves, `other_id` the player's
/// own ship. A Load fires none for a helm it restores.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onhelmtaken")]
#[event_info(DockingEventInfo)]
pub struct OnHelmTakenEvent;

/// The player handed the helm of a docked pair back (`onhelmreleased`).
///
/// An undock that ends a held helm fires [`OnUndockedEvent`] alone.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onhelmreleased")]
#[event_info(DockingEventInfo)]
pub struct OnHelmReleasedEvent;

/// The player's component lock moved to a section of the combat target
/// (`oncomponentlock`).
///
/// Once per section it moves to, whether the aim snapped or the player
/// stepped it. A cleared component lock fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncomponentlock")]
#[event_info(ComponentLockEventInfo)]
pub struct OnComponentLockEvent;

/// Payload for [`OnComponentLockEvent`]: the locked ship, the player's ship
/// and the section.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct ComponentLockEventInfo {
    /// Scenario id of the locked ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Scenario id of the player's ship.
    #[serde(rename = "other_id")]
    pub other_id: String,
    /// Type name of the player's ship.
    #[serde(rename = "other_type_name")]
    pub other_type_name: String,
    /// Authored id of the section on the locked ship.
    #[serde(rename = "section")]
    pub section: String,
}

/// A reload put rounds in a magazine of the player's ship (`onreloaded`).
///
/// Once per batch. Reloads of other ships fire nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onreloaded")]
#[event_info(ReloadedEventInfo)]
pub struct OnReloadedEvent;

/// Payload for [`OnReloadedEvent`]: the player's ship, the section and the
/// rounds of the batch.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct ReloadedEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Authored id of the section that took the batch.
    #[serde(rename = "section")]
    pub section: String,
    /// Rounds the batch put in the magazine.
    #[serde(rename = "count")]
    pub count: u32,
}

/// The Inventory pane took items from the docked hull (`ontaken`).
///
/// Once per stack, a Take all's stacks included. A station's storage reports
/// [`OnWithdrawnEvent`] instead.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ontaken")]
#[event_info(StorageEventInfo)]
pub struct OnTakenEvent;

/// The Inventory pane gave items to the docked hull (`ongiven`).
///
/// Once per stack. A station's storage reports [`OnStoredEvent`] instead.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("ongiven")]
#[event_info(StorageEventInfo)]
pub struct OnGivenEvent;

/// A craft the player asked for finished every batch (`oncrafted`).
///
/// Once per asked recipe: the steps that feed it and a cancelled craft fire
/// nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncrafted")]
#[event_info(CraftedEventInfo)]
pub struct OnCraftedEvent;

/// Payload for [`OnCraftedEvent`]: the ship that crafted, the recipe and the
/// batches.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct CraftedEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Recipe design id.
    #[serde(rename = "recipe")]
    pub recipe: String,
    /// Batches finished.
    #[serde(rename = "count")]
    pub count: u32,
}

/// The Hull pane changed the keys of one section (`onsectionbound`).
///
/// Once per section whose keys changed: a swap reports both sections.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onsectionbound")]
#[event_info(SectionBoundEventInfo)]
pub struct OnSectionBoundEvent;

/// Payload for [`OnSectionBoundEvent`]: the ship, the section and how many
/// inputs fire it now.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct SectionBoundEventInfo {
    /// Scenario id of the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// Type name of that ship.
    #[serde(rename = "type_name")]
    pub type_name: String,
    /// Authored id of the section.
    #[serde(rename = "section")]
    pub section: String,
    /// Inputs that fire it; zero for a thruster back on the main drive.
    #[serde(rename = "count")]
    pub count: u32,
}

/// The player's control moved to another hull (`oncontrolswitched`).
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("oncontrolswitched")]
#[event_info(DockingEventInfo)]
pub struct OnControlSwitchedEvent;

/// The player's refurbishment of a docked wreck finished and the hull is the
/// player's (`onrefurbished`).
///
/// `id` is the hull, `other_id` the ship that paid the parts. A cancelled
/// refurbishment fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onrefurbished")]
#[event_info(DockingEventInfo)]
pub struct OnRefurbishedEvent;

/// A research node or one level of a repeat node completed
/// (`onresearched`).
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onresearched")]
#[event_info(ResearchedEventInfo)]
pub struct OnResearchedEvent;

/// Payload for [`OnResearchedEvent`]: the node.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct ResearchedEventInfo {
    /// Research node design id.
    #[serde(rename = "node")]
    pub node: String,
}

/// The player changed the books of an owned station (`onstationorder`).
///
/// Once per change that was accepted; a refused one fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onstationorder")]
#[event_info(OrderEventInfo)]
pub struct OnStationOrderEvent;

/// The player gave a fleet ship an order (`onfleetorder`).
///
/// Once per order that was accepted; a refused one fires nothing.
#[derive(Debug, Clone, EventKind, Reflect)]
#[event_name("onfleetorder")]
#[event_info(OrderEventInfo)]
pub struct OnFleetOrderEvent;

/// Payload for [`OnStationOrderEvent`] and [`OnFleetOrderEvent`]: the station
/// or the ship, and the order's name.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default, Reflect)]
pub struct OrderEventInfo {
    /// Scenario id of the station or the ship.
    #[serde(rename = "id")]
    pub id: String,
    /// The order: `Transfer`, `Keep`, `Ignore`, `Make`, `BuySlot`, `Assign`,
    /// `Job`, `Ore`, `Move` or `Release` for a station, `Follow` or `Hold`
    /// for a fleet ship.
    #[serde(rename = "order")]
    pub order: String,
}

#[cfg(test)]
mod inventory_event_tests {
    use super::*;

    /// A filter compares against the serialized payload, so the two `as_str`
    /// names must be exactly what serde writes.
    #[test]
    fn the_trade_and_cause_names_are_the_ones_serde_writes() {
        for trade in [ItemTradeType::Buy, ItemTradeType::Sell] {
            let serialized = serde_json::to_value(trade).expect("a unit variant serializes");
            assert_eq!(serialized.as_str(), Some(trade.as_str()));
        }
        for cause in [
            CreditChangeCauseType::Trade,
            CreditChangeCauseType::Take,
            CreditChangeCauseType::Rebuild,
            CreditChangeCauseType::Add,
            CreditChangeCauseType::EscortHire,
            CreditChangeCauseType::StationBuy,
            CreditChangeCauseType::JobReward,
            CreditChangeCauseType::JobRefresh,
            CreditChangeCauseType::Ceasefire,
            CreditChangeCauseType::Craft,
            CreditChangeCauseType::Cheat,
            CreditChangeCauseType::Scenario,
            CreditChangeCauseType::Rescue,
            CreditChangeCauseType::GoalReward,
            CreditChangeCauseType::Transfer,
        ] {
            let serialized = serde_json::to_value(cause).expect("a unit variant serializes");
            assert_eq!(serialized.as_str(), Some(cause.as_str()));
        }
    }

    /// The delta is signed and wide enough for the whole balance range: a
    /// looted strongbox and a full-price purchase both report exactly.
    #[test]
    fn the_credits_delta_is_signed_over_the_whole_range() {
        assert_eq!(CreditsChangedEventInfo::delta(50, 80), 30);
        assert_eq!(CreditsChangedEventInfo::delta(80, 50), -30);
        assert_eq!(
            CreditsChangedEventInfo::delta(u32::MAX, 0),
            -i64::from(u32::MAX)
        );
        assert_eq!(
            CreditsChangedEventInfo::delta(0, u32::MAX),
            i64::from(u32::MAX)
        );
    }

    /// The trade payload keeps the trader under the passive `id` slot and the
    /// trading ship under `other_id`, so one `Entity` filter shape serves
    /// docking and trading alike.
    #[test]
    fn the_trade_payload_names_the_trader_as_the_passive_subject() {
        let info = TradedEventInfo {
            id: "trader".to_string(),
            other_id: "miner".to_string(),
            other_type_name: SPACESHIP_TYPE_NAME.to_string(),
            trade: ItemTradeType::Sell,
            item: "base/StoneOre".to_string(),
            count: 4,
            price_cr: 12,
        };
        let value = serde_json::to_value(&info).expect("the payload serializes");
        assert_eq!(
            value.get(ENTITY_ID_COMPONENT_NAME).and_then(|v| v.as_str()),
            Some("trader")
        );
        assert_eq!(
            value
                .get(ENTITY_OTHER_ID_COMPONENT_NAME)
                .and_then(|v| v.as_str()),
            Some("miner")
        );
        assert_eq!(
            value.get(TRADE_FIELD_NAME).and_then(|v| v.as_str()),
            Some("Sell")
        );
        assert_eq!(
            value.get(PRICE_FIELD_NAME).and_then(|v| v.as_u64()),
            Some(12)
        );
    }
}
