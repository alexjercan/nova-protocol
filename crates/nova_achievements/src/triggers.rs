//! What earns each achievement: one reader per gameplay signal.
//!
//! Each reader filters to the player, then goes through [`Achievements`],
//! which owns the gate and the once-only rule. Typed gameplay events are read
//! where they carry an entity; the scenario event vocabulary ([`GameEvent`])
//! is read for the signals only it names, filtered on the scenario id of the
//! hull the player controls.

use std::collections::HashSet;

use bevy::prelude::*;
use nova_events::prelude::{
    CargoEventInfo, CreditChangeCauseType, CreditsChangedEventInfo, EntityId, EscortHiredEventInfo,
    GameEvent, ItemTradeType, JobHandedInEventInfo, MinedEventInfo, OrbitEventInfo,
    RepairedEventInfo, SectorCoord, SectorEnteredEventInfo, StationBoughtEventInfo,
    TradedEventInfo,
};
use nova_gameplay::prelude::{
    GameItems, GameResearchTree, GoalProgress, GoalRecord, ItemCategoryType, ItemDesignId,
    ItemTransferType, ItemsTransferred, OwnedStationMarker, PlayerKillConfirmed, PlayerResearch,
    PlayerSpaceshipMarker,
};
use nova_scenario::prelude::{
    CurrentOutcome, CurrentScenario, GameStartRoles, OpenWorldSession, ScenarioOutcomeKind,
    TrainingStart,
};
use nova_ship::prelude::{
    ConsumableOutcomeType, ConsumableUsed, DockClamped, DockedShip, HullStrippedWhole,
    RescueCallEnded, RescueEndType,
};
use nova_world_base::{prelude::StationLedgers, OPEN_WORLD_SECTOR_EDGE};
use serde::de::DeserializeOwned;

use crate::{
    award::Achievements,
    catalog::{AchievementType, CAPITAL_RESEARCH, DEEP_SPACE_RADIUS_M},
};

/// The main menu's Scenarios picker launched a scenario. Written by
/// `nova_menu`; read here once the launch has set the game mode.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedFromScenarioMenu;

/// What the current run did toward a two-step achievement. Never saved, and
/// cleared when play ends: a step from another run does not count.
#[derive(Resource, Default, Debug)]
pub(crate) struct RunMemory {
    /// The player's beam carved ore this run.
    mined: bool,
    /// Hulls the player defeated this run.
    defeated: HashSet<Entity>,
}

/// Forget the run.
pub(crate) fn forget_run(mut memory: ResMut<RunMemory>) {
    *memory = RunMemory::default();
}

/// The event's payload as `T`, or `None` when it carries none or another
/// shape.
fn payload<T: DeserializeOwned>(event: &GameEvent) -> Option<T> {
    let data = event.info().data.clone()?;
    match serde_json::from_value(data) {
        Ok(info) => Some(info),
        Err(error) => {
            warn!(
                "achievements: '{}' payload unreadable: {error}",
                event.name()
            );
            None
        }
    }
}

/// Read the scenario events that name the player's hull by its scenario id.
#[expect(
    clippy::too_many_arguments,
    reason = "one observer over the event vocabulary: the player, its dock, the catalog and the run"
)]
pub(crate) fn on_game_event(
    event: On<GameEvent>,
    q_player: Query<&EntityId, With<PlayerSpaceshipMarker>>,
    q_docked: Query<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>,
    items: Option<Res<GameItems>>,
    mut memory: ResMut<RunMemory>,
    mut achievements: Achievements,
) {
    let event = event.event();
    if !achievements.live() {
        return;
    }
    let is_player = |id: &str| !id.is_empty() && q_player.iter().any(|player| player.0 == id);
    match event.name() {
        "onorbitlap" => {
            if payload::<OrbitEventInfo>(event).is_some_and(|info| is_player(&info.other_id)) {
                achievements.unlock(AchievementType::StableOrbit);
            }
        }
        "onmined" => {
            if payload::<MinedEventInfo>(event).is_some_and(|info| is_player(&info.other_id)) {
                memory.mined = true;
            }
        }
        "onpickedup" => {
            if memory.mined
                && payload::<CargoEventInfo>(event).is_some_and(|info| is_player(&info.id))
            {
                achievements.unlock(AchievementType::RockBreaker);
            }
        }
        "ontraded" => {
            let Some(info) = payload::<TradedEventInfo>(event) else {
                return;
            };
            let contraband = items
                .as_deref()
                .and_then(|items| items.get(&ItemDesignId::from(info.item.as_str())))
                .is_some_and(|design| design.category == ItemCategoryType::Contraband);
            if info.trade == ItemTradeType::Sell && contraband && is_player(&info.other_id) {
                achievements.unlock(AchievementType::FreeportRegular);
            }
        }
        "oncreditschanged" => {
            let Some(info) = payload::<CreditsChangedEventInfo>(event) else {
                return;
            };
            if !is_player(&info.id) {
                return;
            }
            if info.cause == CreditChangeCauseType::Ceasefire {
                achievements.unlock(AchievementType::DiplomaticImmunity);
            }
            achievements.count(|career| {
                career.best_credits = career.best_credits.max(info.current_cr);
            });
        }
        "onjobhandedin" => {
            // Only the Jobs pane hands a job in, so it is the player's.
            let Some(info) = payload::<JobHandedInEventInfo>(event) else {
                return;
            };
            achievements.count(|career| career.contracts_handed_in += 1);
            if info.kind == "Distress" {
                achievements.unlock(AchievementType::GoodSamaritan);
            }
        }
        "onrepaired" => {
            if payload::<RepairedEventInfo>(event).is_some_and(|info| is_player(&info.id))
                && q_docked.is_empty()
            {
                achievements.unlock(AchievementType::FieldMechanic);
            }
        }
        "onadded" => {
            if payload::<nova_events::prelude::AddedEventInfo>(event)
                .is_some_and(|info| is_player(&info.id))
            {
                achievements.unlock(AchievementType::CustomRig);
            }
        }
        "onescorthired" => {
            if payload::<EscortHiredEventInfo>(event).is_some_and(|info| is_player(&info.id)) {
                achievements.unlock(AchievementType::Wingman);
            }
        }
        "onstationbought" => {
            if payload::<StationBoughtEventInfo>(event).is_some_and(|info| is_player(&info.id)) {
                achievements.unlock(AchievementType::LandlordOfTheVoid);
            }
        }
        "onsectorentered" => {
            // Only the open world's observer crosses sectors.
            let Some(info) = payload::<SectorEnteredEventInfo>(event) else {
                return;
            };
            let centre = SectorCoord::new(info.x, info.y, info.z).centre(OPEN_WORLD_SECTOR_EDGE);
            if centre.length().get() >= DEEP_SPACE_RADIUS_M {
                achievements.unlock(AchievementType::DeepSpacePioneer);
            }
        }
        _ => {}
    }
}

/// Count a defeat the player earned, and remember the hull for the docking
/// and looting achievements.
pub(crate) fn on_player_kill(
    kill: On<PlayerKillConfirmed>,
    mut memory: ResMut<RunMemory>,
    mut achievements: Achievements,
) {
    if !achievements.live() {
        return;
    }
    memory.defeated.insert(kill.ship);
    achievements.count(|career| career.ships_defeated += 1);
    if kill.railgun {
        achievements.unlock(AchievementType::Railgunner);
    }
}

/// The player's clamp closed: the first dock, and a dock with a hull the
/// player defeated.
pub(crate) fn on_dock_clamped(
    clamped: On<DockClamped>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    memory: Res<RunMemory>,
    mut achievements: Achievements,
) {
    let Ok(&ChildOf(hull)) = q_child_of.get(clamped.entity) else {
        return;
    };
    if !q_player.contains(hull) {
        return;
    }
    achievements.unlock(AchievementType::FirstDock);
    if memory.defeated.contains(&clamped.partner) {
        achievements.unlock(AchievementType::DeadStickDock);
    }
}

/// A Take from a docked hull the player defeated.
pub(crate) fn on_items_transferred(
    transferred: On<ItemsTransferred>,
    memory: Res<RunMemory>,
    mut achievements: Achievements,
) {
    if transferred.transfer == ItemTransferType::Take
        && memory.defeated.contains(&transferred.partner)
    {
        achievements.unlock(AchievementType::StandAndDeliver);
    }
}

/// The player stripped a hull whole.
pub(crate) fn on_hull_stripped_whole(
    stripped: On<HullStrippedWhole>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut achievements: Achievements,
) {
    if q_player.contains(stripped.ship) {
        achievements.unlock(AchievementType::DownToTheBolts);
    }
}

/// Control moved onto a station the player owns.
pub(crate) fn on_control_taken(
    added: On<Add<PlayerSpaceshipMarker>>,
    q_owned: Query<(), With<OwnedStationMarker>>,
    mut achievements: Achievements,
) {
    if q_owned.contains(added.entity) {
        achievements.unlock(AchievementType::FlyingBrick);
    }
}

/// A repair item used while undocked.
pub(crate) fn read_consumables_used(
    mut used: MessageReader<ConsumableUsed>,
    q_player: Query<Has<DockedShip>, With<PlayerSpaceshipMarker>>,
    mut achievements: Achievements,
) {
    for used in used.read() {
        if used.outcome != ConsumableOutcomeType::Started {
            continue;
        }
        if q_player.get(used.ship) == Ok(false) {
            achievements.unlock(AchievementType::FieldMechanic);
        }
    }
}

/// The player's SOS answered.
pub(crate) fn read_rescues(
    mut ended: MessageReader<RescueCallEnded>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut achievements: Achievements,
) {
    for ended in ended.read() {
        if matches!(ended.end, RescueEndType::Answered { .. }) && q_player.contains(ended.ship) {
            achievements.unlock(AchievementType::Mayday);
        }
    }
}

/// The Scenarios picker launched a scenario.
pub(crate) fn read_scenario_menu_plays(
    mut played: MessageReader<PlayedFromScenarioMenu>,
    mut achievements: Achievements,
) {
    if played.read().count() > 0 {
        achievements.unlock(AchievementType::CustomScenario);
    }
}

/// A won Basic Training.
pub(crate) fn read_training_victory(
    outcome: Option<Res<CurrentOutcome>>,
    scenario: Option<Res<CurrentScenario>>,
    training: Option<Res<TrainingStart>>,
    mut achievements: Achievements,
) {
    let (Some(outcome), Some(scenario), Some(training)) = (outcome, scenario, training) else {
        return;
    };
    // An outcome flips at most once per scenario.
    if !outcome.is_changed() {
        return;
    }
    let won = outcome
        .0
        .as_ref()
        .is_some_and(|config| config.outcome == ScenarioOutcomeKind::Victory);
    let is_training = match (&scenario.0, &training.0) {
        (Some(config), Some(start)) => config.id == *start,
        _ => false,
    };
    if won && is_training {
        achievements.unlock(AchievementType::AcademyGraduate);
    }
}

/// Completed research: a capital technology, or any repeating node.
pub(crate) fn read_research(
    research: Res<PlayerResearch>,
    tree: Option<Res<GameResearchTree>>,
    mut achievements: Achievements,
) {
    if !research.is_changed() {
        return;
    }
    if research
        .done
        .iter()
        .any(|node| CAPITAL_RESEARCH.contains(&node.as_str()))
    {
        achievements.unlock(AchievementType::CapitalClass);
    }
    let Some(tree) = tree else {
        return;
    };
    if research
        .done
        .iter()
        .any(|node| tree.get(node).is_some_and(|design| design.repeats))
    {
        achievements.unlock(AchievementType::BleedingEdge);
    }
}

/// The books of the stations the player owns: a worker on them, and a
/// production slot running beside one.
pub(crate) fn read_station_ledgers(ledgers: Res<StationLedgers>, mut achievements: Achievements) {
    if !ledgers.is_changed() {
        return;
    }
    for (_, ledger) in ledgers.iter() {
        if ledger.workers.is_empty() {
            continue;
        }
        achievements.unlock(AchievementType::Wingman);
        if ledger.slots.iter().any(|slot| slot.make.is_some()) {
            achievements.unlock(AchievementType::Industrialist);
        }
    }
}

/// A charter met: every step of the session role's goal is paid.
pub(crate) fn read_charter(
    record: Res<GoalRecord>,
    progress: Res<GoalProgress>,
    session: Option<Res<OpenWorldSession>>,
    roles: Option<Res<GameStartRoles>>,
    mut achievements: Achievements,
) {
    if !record.is_changed() && !progress.is_changed() {
        return;
    }
    let Some(session) = session else {
        return;
    };
    let role = session.role.as_str();
    if progress.is_empty()
        || achievements
            .progress()
            .career
            .chartered_roles
            .contains(role)
        || record
            .met_at(progress.steps.iter().map(|step| &step.id))
            .is_none()
    {
        return;
    }
    achievements.count(|career| {
        career.chartered_roles.insert(role.to_string());
    });
    achievements.unlock(AchievementType::CharterComplete);
    let Some(roles) = roles else {
        return;
    };
    let (have, need) = achievements
        .progress()
        .roles_chartered(roles.iter().map(|role| role.id.as_str()));
    if need > 0 && have == need {
        achievements.unlock(AchievementType::AllRolesCharter);
    }
}
