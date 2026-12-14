//! Scenario events bridged from the gameplay events their owners raise.
//!
//! A system outside this crate that moves player state raises a gameplay
//! event where it does it and names no scenario event. One observer here
//! per gameplay event is the only path from it to its scenario event, so
//! the payload is built in one place. A Load restores the state in place
//! and raises none of the gameplay events, so it fires none of these.
//!
//! The job events: the Jobs pane and the open world raise [`JobAccepted`],
//! [`JobDone`], [`JobHandedIn`] and [`JobDropped`], which fire
//! `OnJobAccepted`, `OnJobDone`, `OnJobHandedIn` and `OnJobDropped` through
//! one payload builder, so the four payloads cannot drift apart. A job
//! hailed in space fires none of them ([`job_event_info`]).
//!
//! The goal events: the open world raises [`GoalStepDone`] and the Jobs
//! pane [`GoalStepHandedIn`], which fire `OnGoalStepDone` and
//! `OnGoalStepHandedIn` with the step's number in the chain and its reward.
//!
//! The relation event: every site that steps a civilization's table relation
//! raises [`RelationChanged`], which fires `OnRelationChanged`.
//!
//! The item-use event: `use_consumables` (`nova_ship`) writes one
//! [`ConsumableUsed`] per request; a `Started` one, which took the item and
//! started its effect, fires `OnItemUsed`. A refusal took nothing and fires
//! nothing. The bridge is a system after [`ConsumableSystems`], since the
//! use is a message, not an observed event. A ship with no scenario id or
//! type name still uses the item but fires nothing: a ship spawned from a
//! scenario object carries both (`base_scenario_object` and
//! `spaceship_scenario_object`), so only a code-built fixture lacks them.
//!
//! The interface event: the interface toggle moves [`PauseStates`] from
//! flight into the interface, and that transition fires `OnInterfaceOpened`.
//! A state change, not a gameplay event, so it is a transition system rather
//! than an observer.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::{ConsumableOutcomeType, ConsumableSystems, ConsumableUsed};

/// Register every bridge.
pub(crate) fn register_bridged_events(app: &mut App) {
    app.add_observer(fire_job_accepted);
    app.add_observer(fire_job_done);
    app.add_observer(fire_job_handed_in);
    app.add_observer(fire_job_dropped);
    app.add_observer(fire_goal_step_done);
    app.add_observer(fire_goal_step_handed_in);
    app.add_observer(fire_relation_changed);
    // `SpaceshipSectionPlugin` registers it too; a rig without that plugin
    // still runs the bridge.
    app.add_message::<ConsumableUsed>();
    app.add_systems(Update, fire_item_used.after(ConsumableSystems));
}

/// Fire `OnItemUsed` for every use this frame that started its effect. See
/// the module docs.
fn fire_item_used(
    mut used: MessageReader<ConsumableUsed>,
    q_ids: Query<(&EntityId, &EntityTypeName)>,
    mut commands: Commands,
) {
    for used in used.read() {
        if used.outcome != ConsumableOutcomeType::Started {
            continue;
        }
        let Ok((id, type_name)) = q_ids.get(used.ship) else {
            debug!(
                "fire_item_used: ship {:?} has no scenario id; OnItemUsed skipped",
                used.ship
            );
            continue;
        };
        commands.fire::<OnItemUsedEvent>(ItemUsedEventInfo {
            id: id.0.clone(),
            type_name: type_name.0.clone(),
            item: used.item.to_string(),
        });
    }
}

/// Register the `OnInterfaceOpened` transition system.
pub(crate) fn register_interface_opened(app: &mut App) {
    app.add_systems(
        OnTransition {
            exited: PauseStates::Unpaused,
            entered: PauseStates::Interface,
        },
        fire_interface_opened,
    );
}

fn fire_interface_opened(mut commands: Commands) {
    commands.fire::<OnInterfaceOpenedEvent>(OnInterfaceOpenedEventInfo);
}

/// The payload every job event carries for `job`. `post_key` is the key a
/// scenario's `PostJob` posted the job under, and empty for a job a board
/// slot or a visit posted.
///
/// `None` for a job hailed in space, which fires no job event: a scenario's
/// job handlers speak for station boards (a first-delivery bonus, a line
/// that sends the player back to the board),
/// and a hail is taken, paid and lost with no station.
fn job_event_info(job: &Job) -> Option<JobEventInfo> {
    if job.id.is_hail() {
        return None;
    }
    Some(JobEventInfo {
        id: job.id.to_string(),
        kind: job.kind.name().to_string(),
        station: job.id.poster.to_string(),
        reward_cr: job.reward.total_cr(),
        post_key: job.id.post_key().unwrap_or_default().to_string(),
    })
}

fn fire_job_accepted(accepted: On<JobAccepted>, mut commands: Commands) {
    if let Some(info) = job_event_info(&accepted.job) {
        commands.fire::<OnJobAcceptedEvent>(info);
    }
}

fn fire_job_done(done: On<JobDone>, mut commands: Commands) {
    if let Some(info) = job_event_info(&done.job) {
        commands.fire::<OnJobDoneEvent>(info);
    }
}

/// Binds the paid hull itself to `other_id`, so a `$other_id` grant pays
/// that hull even if a Switch takes its id or its addressability before the
/// handler runs. `other_id` is the hull's id when the hand-in is raised, and
/// empty for a hull with none.
fn fire_job_handed_in(handed_in: On<JobHandedIn>, q_id: Query<&EntityId>, mut commands: Commands) {
    if let Some(info) = job_event_info(&handed_in.job) {
        let other_id = q_id
            .get(handed_in.hull)
            .map_or_else(|_| String::new(), |id| id.0.clone());
        let info = GameEventInfo::from(JobHandedInEventInfo::new(info, other_id))
            .with_other_hull(handed_in.hull);
        commands.trigger(GameEvent::new(OnJobHandedInEvent::name(), info));
    }
}

fn fire_job_dropped(dropped: On<JobDropped>, mut commands: Commands) {
    if let Some(info) = job_event_info(&dropped.job) {
        commands.fire::<OnJobDroppedEvent>(JobDroppedEventInfo::new(info, dropped.cause));
    }
}

/// The payload both goal events carry: the step's number in the chain, 1
/// for the first, and its reward.
fn goal_step_event_info(step: usize, reward_cr: u32) -> GoalStepEventInfo {
    GoalStepEventInfo {
        step: u32::try_from(step + 1).expect("a goal has fewer than u32::MAX steps"),
        reward_cr,
    }
}

fn fire_goal_step_done(done: On<GoalStepDone>, mut commands: Commands) {
    commands.fire::<OnGoalStepDoneEvent>(goal_step_event_info(done.step, done.reward_cr));
}

fn fire_goal_step_handed_in(handed_in: On<GoalStepHandedIn>, mut commands: Commands) {
    commands
        .fire::<OnGoalStepHandedInEvent>(goal_step_event_info(handed_in.step, handed_in.reward_cr));
}

fn fire_relation_changed(changed: On<RelationChanged>, mut commands: Commands) {
    let RelationChanged(step) = *changed;
    commands.fire::<OnRelationChangedEvent>(RelationChangedEventInfo {
        civilization: step.civilization.to_string(),
        from: step.from.name().to_string(),
        to: step.to.name().to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every scenario event that passed, as its name and the scalar fields
    /// of its payload.
    #[derive(Resource, Default)]
    struct Fired(Vec<(&'static str, Vec<(String, String)>)>);

    fn bridge_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<Fired>();
        register_bridged_events(&mut app);
        app.add_observer(|event: On<GameEvent>, mut fired: ResMut<Fired>| {
            let info = event.info();
            let fields = info
                .field_names()
                .into_iter()
                .map(|name| {
                    let value = match info.field(name).expect("a listed field reads") {
                        GameEventField::Text(text) => text.to_string(),
                        GameEventField::Number(number) => number.to_string(),
                        GameEventField::Boolean(flag) => flag.to_string(),
                    };
                    (name.to_string(), value)
                })
                .collect();
            fired.0.push((event.name(), fields));
        });
        app
    }

    /// A recovery station `cluster_0_0_0_station_0` posted on slot 1,
    /// posting 2, for 420 cr.
    fn recovery() -> Job {
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::slot(station.clone(), 1, 2),
            kind: JobType::Salvage {
                wreck: GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_wreck", 0),
                wreck_name: "Wreck".to_string(),
                item: ItemDesignId::from("base/IronOre"),
                count: 4,
            },
            target: station,
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(420),
        }
    }

    fn fields(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// `job_fields` with the paid hull's `other_id`, in field-name order.
    fn handed_in_fields(job_fields: &[(&str, &str)], hull: &str) -> Vec<(String, String)> {
        let mut pairs = job_fields.to_vec();
        pairs.push((ENTITY_OTHER_ID_COMPONENT_NAME, hull));
        pairs.sort_by_key(|(name, _)| *name);
        fields(&pairs)
    }

    /// A ship with `kits` repair kits and one section at `health` of 100;
    /// `ids` gives it the scenario id `player` and the spaceship type name.
    fn spawn_kit_ship(app: &mut App, kits: u32, health: f32, ids: bool) -> Entity {
        let items = nova_gameplay::test_support::test_items();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                Transform::default(),
                ShipInventory::new(
                    &items,
                    1_000_000,
                    [(ItemDesignId::from("base/RepairKit"), kits)],
                ),
            ))
            .id();
        if ids {
            app.world_mut().entity_mut(ship).insert((
                EntityId::new("player"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ));
        }
        app.world_mut().spawn((
            SectionMarker,
            Health {
                current: health,
                max: 100.0,
            },
            ChildOf(ship),
        ));
        ship
    }

    fn kits(app: &App, ship: Entity) -> u32 {
        app.world()
            .get::<ShipInventory>(ship)
            .unwrap()
            .count(&ItemDesignId::from("base/RepairKit"))
    }

    /// Only a use that took the item and started its effect fires
    /// `OnItemUsed`, once, with the ship and the item. A second use in the
    /// same frame and a use with nothing to repair are refused, keep their
    /// kit and fire nothing. A ship with no scenario id still uses its kit
    /// but fires nothing.
    #[test]
    fn only_a_started_item_use_fires_on_item_used_with_the_ship_and_item() {
        use nova_ship::prelude::{use_consumables, ConsumableUseRequest};

        let mut app = bridge_app();
        app.insert_resource(GameConsumables::new([ConsumableDesign {
            item: ItemDesignId::from("base/RepairKit"),
            effect: ConsumableType::Repair {
                health: 80.0,
                duration_secs: 10.0,
            },
        }]));
        app.add_message::<ConsumableUseRequest>();
        app.add_systems(Update, use_consumables.in_set(ConsumableSystems));
        let damaged = spawn_kit_ship(&mut app, 2, 10.0, true);
        let whole = spawn_kit_ship(&mut app, 1, 100.0, true);
        let fixture = spawn_kit_ship(&mut app, 1, 10.0, false);
        app.update();
        let request = |ship| ConsumableUseRequest {
            ship,
            item: ItemDesignId::from("base/RepairKit"),
        };
        for ship in [damaged, damaged, whole, fixture] {
            app.world_mut().write_message(request(ship));
        }
        app.update();

        assert_eq!(
            app.world().resource::<Fired>().0,
            [(
                OnItemUsedEvent::name(),
                fields(&[
                    (ENTITY_ID_COMPONENT_NAME, "player"),
                    (ITEM_FIELD_NAME, "base/RepairKit"),
                    (ENTITY_TYPE_NAME_COMPONENT_NAME, SPACESHIP_TYPE_NAME),
                ])
            )]
        );
        assert_eq!(kits(&app, damaged), 1);
        assert_eq!(kits(&app, whole), 1);
        assert_eq!(kits(&app, fixture), 0);
    }

    #[test]
    fn each_job_step_fires_its_event_once_with_the_job_s_fields() {
        let job = recovery();
        let station = job.id.poster.to_string();
        let id = format!("{station}#1.2");
        let job_fields = [
            (ENTITY_ID_COMPONENT_NAME, id.as_str()),
            (JOB_KIND_FIELD_NAME, "Salvage"),
            (JOB_POST_KEY_FIELD_NAME, ""),
            (JOB_REWARD_FIELD_NAME, "420"),
            (JOB_STATION_FIELD_NAME, station.as_str()),
        ];
        let mut app = bridge_app();
        let hull = app.world_mut().spawn(EntityId::new("owned_hull_0")).id();

        app.world_mut().trigger(JobAccepted { job: job.clone() });
        app.world_mut().trigger(JobDone { job: job.clone() });
        app.world_mut().trigger(JobHandedIn {
            job: job.clone(),
            code: "JOB-1".to_string(),
            hull,
        });
        app.world_mut().flush();

        assert_eq!(
            app.world().resource::<Fired>().0,
            [
                (OnJobAcceptedEvent::name(), fields(&job_fields)),
                (OnJobDoneEvent::name(), fields(&job_fields)),
                (
                    OnJobHandedInEvent::name(),
                    handed_in_fields(&job_fields, "owned_hull_0")
                ),
            ]
        );
    }

    #[test]
    fn a_job_hailed_in_space_fires_no_job_event() {
        let caller = GeneratedBodyId::new(SectorCoord::ORIGIN, "encounter_0_caller", 0);
        let job = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::hail(caller.clone(), 0),
            kind: JobType::Distress {
                caller: caller.clone(),
            },
            target: caller,
            leg_m: 6_000,
            threat: 0,
            reward: JobReward::flat(380),
        };
        let mut app = bridge_app();
        let hull = app.world_mut().spawn(EntityId::new("player")).id();

        app.world_mut().trigger(JobAccepted { job: job.clone() });
        app.world_mut().trigger(JobDone { job: job.clone() });
        app.world_mut().trigger(JobHandedIn {
            job: job.clone(),
            code: "JOB-1".to_string(),
            hull,
        });
        for cause in [JobDropCauseType::Lost, JobDropCauseType::Abandoned] {
            app.world_mut().trigger(JobDropped {
                job: job.clone(),
                cause,
            });
        }
        app.world_mut().flush();

        let fired = &app.world().resource::<Fired>().0;
        assert!(fired.is_empty(), "a hail job fired {fired:?}");
    }

    #[test]
    fn a_scenario_s_job_carries_its_key_at_every_step() {
        let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "cluster_0_0_0_station", 0);
        let job = Job {
            job_id: None,
            item_ask_cr: 0,
            target_sections: 0,
            id: JobId::scenario(station.clone(), "walk"),
            kind: JobType::Delivery {
                item: ItemDesignId::from("base/IronOre"),
                count: 4,
            },
            target: station.clone(),
            leg_m: 0,
            threat: 0,
            reward: JobReward::flat(90),
        };
        let station = station.to_string();
        let id = format!("{station}#walk");
        let job_fields = [
            (ENTITY_ID_COMPONENT_NAME, id.as_str()),
            (JOB_KIND_FIELD_NAME, "Delivery"),
            (JOB_POST_KEY_FIELD_NAME, "walk"),
            (JOB_REWARD_FIELD_NAME, "90"),
            (JOB_STATION_FIELD_NAME, station.as_str()),
        ];
        let mut app = bridge_app();
        let hull = app.world_mut().spawn(EntityId::new("player")).id();

        app.world_mut().trigger(JobAccepted { job: job.clone() });
        app.world_mut().trigger(JobHandedIn {
            job: job.clone(),
            code: "JOB-1".to_string(),
            hull,
        });
        app.world_mut().trigger(JobDropped {
            job: job.clone(),
            cause: JobDropCauseType::Abandoned,
        });
        app.world_mut().flush();

        let mut dropped = vec![(JOB_DROP_CAUSE_FIELD_NAME, "Abandoned")];
        dropped.extend(job_fields);
        assert_eq!(
            app.world().resource::<Fired>().0,
            [
                (OnJobAcceptedEvent::name(), fields(&job_fields)),
                (
                    OnJobHandedInEvent::name(),
                    handed_in_fields(&job_fields, "player")
                ),
                (OnJobDroppedEvent::name(), fields(&dropped)),
            ]
        );
    }

    #[test]
    fn a_dropped_job_fires_one_event_that_names_its_cause() {
        let job = recovery();
        let station = job.id.poster.to_string();
        let id = job.id.to_string();
        let mut app = bridge_app();

        for cause in [JobDropCauseType::Lost, JobDropCauseType::Abandoned] {
            app.world_mut().trigger(JobDropped {
                job: job.clone(),
                cause,
            });
        }
        app.world_mut().flush();

        let dropped = |cause: &str| {
            (
                OnJobDroppedEvent::name(),
                fields(&[
                    (JOB_DROP_CAUSE_FIELD_NAME, cause),
                    (ENTITY_ID_COMPONENT_NAME, id.as_str()),
                    (JOB_KIND_FIELD_NAME, "Salvage"),
                    (JOB_POST_KEY_FIELD_NAME, ""),
                    (JOB_REWARD_FIELD_NAME, "420"),
                    (JOB_STATION_FIELD_NAME, station.as_str()),
                ]),
            )
        };
        assert_eq!(
            app.world().resource::<Fired>().0,
            [dropped("Lost"), dropped("Abandoned")]
        );
    }

    /// A goal step's done and its hand-in each fire their event once, the
    /// step numbered from 1 as `GOAL-n` names it.
    #[test]
    fn each_goal_step_event_fires_once_with_the_step_number_and_reward() {
        let mut app = bridge_app();

        app.world_mut().trigger(GoalStepDone {
            step: 0,
            reward_cr: 3_000,
        });
        app.world_mut().trigger(GoalStepHandedIn {
            step: 0,
            reward_cr: 3_000,
        });
        app.world_mut().flush();

        let step = fields(&[("reward_cr", "3000"), ("step", "1")]);
        assert_eq!(
            app.world().resource::<Fired>().0,
            [
                (OnGoalStepDoneEvent::name(), step.clone()),
                (OnGoalStepHandedInEvent::name(), step),
            ]
        );
    }

    #[test]
    fn a_relation_step_fires_one_event_with_the_civilization_and_both_relations() {
        let mut app = bridge_app();

        app.world_mut().trigger(RelationChanged(RelationStep {
            civilization: CivilizationId {
                world_seed: 7,
                node: [1, -2, 0],
            },
            from: RelationType::Neutral,
            to: RelationType::Enemy,
        }));
        app.world_mut().flush();

        assert_eq!(
            app.world().resource::<Fired>().0,
            [(
                OnRelationChangedEvent::name(),
                fields(&[
                    (RELATION_CIVILIZATION_FIELD_NAME, "civ_1_n2_0@7"),
                    (RELATION_FROM_FIELD_NAME, "Neutral"),
                    (RELATION_TO_FIELD_NAME, "Enemy"),
                ]),
            )]
        );
    }
}
