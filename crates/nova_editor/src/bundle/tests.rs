//! What a save is made of, and what a load gets back out of it.

use bevy::ecs::system::RunSystemOnce;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::AssetRef;
use nova_input::prelude::InputSource;
use nova_scenario::prelude::{
    AnchorConfig, BaseScenarioObjectConfig, CinematicActionConfig, EntityFilterConfig, EventConfig,
    EventFilterConfig, InterfaceFeatureType, NextScenarioActionConfig, ObjectiveActionConfig,
    OutcomeActionConfig, PlayerControllerConfig, ScenarioEventConfig, ScenarioOutcomeKind,
    ScenarioWorldType, SectionSource, SequenceStepConfig, ShipDesign, ShipLook, SpaceshipConfig,
};
use nova_ship::prelude::{
    BaseSectionConfig, HullSectionConfig, SectionConfig, SectionConfigPatch, SectionKind,
};

use super::*;
use crate::{
    event::ScriptNodes,
    node::{spawn_section_node, EditContext, ObjectNode, ObjectNodes, ScenarioNode, SectionNodes},
    project::tests::saved_and_read,
    scenario::{lower_fleet, world_objects, world_script, world_settings},
    station::StationCatalogs,
};

/// The scenario these fixtures pretend a file was written under.
const SAVED_ID: &str = "editor/saved_range";

/// Lift the one scenario `items` hold.
fn lift_content(items: &[AssetDraft]) -> Option<LiftedDocument> {
    let id = items.iter().find_map(|item| match item {
        AssetDraft::Scenario(scenario) => Some(scenario.id.clone()),
        _ => None,
    })?;
    lift_scenario(items.iter(), id.as_str())
}

fn section(id: &str) -> SpaceshipSectionConfig {
    SpaceshipSectionConfig {
        id: id.to_string(),
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype("base/light_hull_section"),
    }
}

/// The design scenario [`SAVED_ID`] owns for its node `node`.
fn design(node: &str) -> AssetDraft {
    AssetDraft::Ship(ShipDesignPrototype {
        id: design_id(SAVED_ID, node).as_str().into(),
        name: node.to_string(),
        design: ShipDesign {
            sections: vec![section("hull_1")],
            ..default()
        },
    })
}

fn spawn(object: ScenarioObjectConfig) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(object)
}

fn object(id: &str) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: id.to_string(),
            position: Meters3::new(10.0, 20.0, 30.0),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Anchor(AnchorConfig {
            body_radius: Meters(10.0),
            mass: None,
        }),
    }
}

fn instance(
    id: &str,
    design: ShipDesignSource,
    controller: SpaceshipController,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: id.to_string(),
            position: Meters3::new(40.0, 0.0, -80.0),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design,
            controller,
            ..default()
        }),
    }
}

fn scenario(actions: Vec<EventActionConfig>) -> AssetDraft {
    AssetDraft::Scenario(ScenarioConfig {
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            SAVED_ID.to_string(),
            "Saved Range".to_string(),
            "scenarios/space.cube.png".into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    })
}

/// A spaceship pointing at a design the same file carries is the editor's own
/// work and comes back as a ship node - with the design's structure, not a
/// copy the instance was carrying, and the style its spawn names.
#[test]
fn a_spaceship_that_names_this_files_design_lifts_as_a_ship() {
    let items = vec![
        design("ship_1"),
        scenario(vec![spawn({
            let mut object = instance(
                "player_spaceship",
                ShipDesignSource::prototype(design_id(SAVED_ID, "ship_1").as_str()),
                SpaceshipController::Player(PlayerControllerConfig::default()),
            );
            if let ScenarioObjectKind::Spaceship(ship) = &mut object.kind {
                ship.look = ShipLook::styled("worn");
            }
            object
        })]),
    ];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    assert!(lifted.objects.is_empty(), "the ship is not also an object");
    assert_eq!(lifted.ships.len(), 1);
    let ship = &lifted.ships[0];
    assert_eq!(ship.id, "ship_1", "the node is named by its design");
    assert_eq!(ship.driver, ShipDriver::Player);
    assert_eq!(ship.pose.translation, Vec3::new(4.0, 0.0, -8.0));
    assert_eq!(ship.style.as_deref(), Some("worn"));
    assert_eq!(ship.sections.len(), 1);
}

/// A hull naming a prototype nothing here carries stays an object. The editor
/// would have to invent the sections it cannot read, and a design it cannot
/// show is not one it should offer to edit.
#[test]
fn a_hull_this_file_lacks_stays_an_object() {
    let items = vec![
        design("ship_1"),
        scenario(vec![spawn(instance(
            "foreign",
            ShipDesignSource::prototype("some_other_mods_corvette"),
            SpaceshipController::None,
        ))]),
    ];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    assert!(lifted.ships.is_empty());
    assert_eq!(lifted.objects.len(), 1);
    assert_eq!(lifted.objects[0].base.id, "foreign");
}

/// Layout is a handler that does nothing but place objects. A handler that
/// spawns and then talks is a beat of the script, and it keeps its spawn.
#[test]
fn only_a_pure_start_spawn_handler_is_layout() {
    let items = vec![AssetDraft::Scenario(ScenarioConfig {
        events: vec![
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: vec![spawn(object("anchor_1"))],
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: vec![
                    spawn(object("mixed_1")),
                    EventActionConfig::DebugMessage(
                        nova_scenario::prelude::DebugMessageActionConfig {
                            message: "script".to_string(),
                        },
                    ),
                ],
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnDestroyed,
                once: None,
                filters: vec![],
                actions: vec![spawn(object("wreck_1"))],
            },
        ],
        ..ScenarioConfig::new(
            SAVED_ID.to_string(),
            "Saved Range".to_string(),
            "scenarios/space.cube.png".into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    })];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    assert_eq!(lifted.objects.len(), 1);
    assert_eq!(lifted.objects[0].base.id, "anchor_1");
    assert_eq!(lifted.script.len(), 2, "the other two handlers are script");
    assert!(
        lifted.script.iter().all(|event| event
            .actions
            .iter()
            .any(|action| matches!(action, EventActionConfig::SpawnScenarioObject(_)))),
        "and neither of them lost the object it spawns"
    );
}

/// The range's name for ITSELF is the sandbox, whatever id the file it came
/// out of was written under.
///
/// The seeded death handler offers this range again, and the lowering points
/// that retry at whichever range it is writing - the save slot's own id in a
/// file. Lift it back verbatim and Play would lower the document into
/// `editor_sandbox` beside a retry naming the slot, which the content lint
/// rejects as a dangling reference: a saved range would refuse to start.
#[test]
fn a_retry_naming_the_saved_range_comes_back_naming_the_sandbox() {
    let items = vec![scenario(vec![EventActionConfig::NextScenario(
        NextScenarioActionConfig {
            scenario_id: SAVED_ID.to_string(),
            linger: true,
            delay: None,
        },
    )])];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    let EventActionConfig::NextScenario(retry) = &lifted.script[0].actions[0] else {
        panic!(
            "the retry survives the lift: {:?}",
            lifted.script[0].actions
        );
    };
    assert_eq!(
        retry.scenario_id,
        crate::scenario::SANDBOX_ID,
        "an opened document names itself the sandbox again"
    );
}

/// And a retry naming some OTHER scenario is the builder's own chain, which
/// the lift must leave exactly where they pointed it.
#[test]
fn a_retry_naming_another_scenario_is_left_alone() {
    let items = vec![scenario(vec![EventActionConfig::NextScenario(
        NextScenarioActionConfig {
            scenario_id: "broadside".to_string(),
            linger: false,
            delay: None,
        },
    )])];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    let EventActionConfig::NextScenario(next) = &lifted.script[0].actions[0] else {
        panic!(
            "the chain survives the lift: {:?}",
            lifted.script[0].actions
        );
    };
    assert_eq!(next.scenario_id, "broadside");
}

/// A hand-written inline hull has no design file to go to: a node would write
/// one, and the spawn would stop being what the modder wrote.
#[test]
fn a_hand_written_inline_hull_stays_as_authored() {
    let items = [scenario(vec![spawn(instance(
        "inline_hulk",
        ShipDesignSource::Inline(ShipDesign {
            sections: vec![section("spine")],
            ..default()
        }),
        SpaceshipController::None,
    ))])];

    let lifted = lift_scenario(items.iter(), SAVED_ID).expect("it is a document");

    assert!(lifted.ships.is_empty());
    assert_eq!(lifted.objects[0].base.id, "inline_hulk");
}

/// A content file with nothing but designs is a legal mod and not a document.
#[test]
fn a_file_with_no_scenario_is_not_a_document() {
    assert!(lift_content(&[design("ship_1")]).is_none());
}

/// The player's keys ride the instance's input mapping, which is where a
/// spawned ship reads them, and come back keyed by the same section ids.
#[test]
fn the_players_keys_come_back_on_the_sections_that_fire_them() {
    let mut mapping = PlayerControllerConfig::default();
    mapping
        .input_mapping
        .insert("hull_1".to_string(), vec![InputSource::from(KeyCode::KeyW)]);
    let items = vec![
        design("ship_1"),
        scenario(vec![spawn(instance(
            "player_spaceship",
            ShipDesignSource::prototype(design_id(SAVED_ID, "ship_1").as_str()),
            SpaceshipController::Player(mapping),
        ))]),
    ];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    let ship = &lifted.ships[0];
    assert_eq!(
        ship.binds.get("hull_1"),
        Some(&vec![InputSource::from(KeyCode::KeyW)])
    );
}

/// The counter resumes above every id already in use, so the next mint is new.
#[test]
fn the_id_counter_resumes_above_what_is_already_there() {
    assert_eq!(
        resume_ordinal(["asteroid_2", "beacon_11", "picket_warden", "ship_1"]),
        11
    );
}

/// A document of authored ids alone - nothing minted - leaves the counter at
/// the start, which is what an untouched document has.
#[test]
fn authored_ids_alone_leave_the_counter_at_zero() {
    assert_eq!(resume_ordinal(["picket_warden", "beacon_veil"]), 0);
}

/// A document with a ship on it, ready to lower.
///
/// Built by hand rather than through `found_document`: the seeded stock range
/// is 20-odd objects of scenery, and what this exercises is the shape of the
/// file, not how much of it there is.
fn document(world: &mut World) -> Entity {
    let scenario = world
        .spawn((
            crate::node::ScenarioNode::default(),
            NodeId("scenario".to_string()),
            NextChildOrdinal::default(),
            Transform::default(),
        ))
        .id();
    let ship = world
        .spawn((
            ShipNode {
                name: "Kestrel".to_string(),
                style: Some("worn".to_string()),
                driver: ShipDriver::Player,
                ..default()
            },
            NodeId("ship_1".to_string()),
            NextChildOrdinal::default(),
            Transform::from_xyz(12.0, 0.0, -4.0),
            ChildOf(scenario),
        ))
        .id();
    world.spawn((
        SectionNode {
            source: SectionSource::prototype("base/light_hull_section"),
            binds: vec![InputSource::from(KeyCode::KeyW)],
        },
        NodeId("hull_1".to_string()),
        Transform::from_xyz(0.0, 0.0, 1.0),
        ChildOf(ship),
    ));
    world.spawn((
        ObjectNode {
            name: "Rock".to_string(),
            kind: ScenarioObjectKind::Anchor(AnchorConfig {
                body_radius: Meters(30.0),
                mass: None,
            }),
        },
        NodeId("anchor_4".to_string()),
        Transform::from_xyz(-30.0, 5.0, 0.0),
        ChildOf(scenario),
    ));
    scenario
}

/// Lower whatever document `world` holds into content items.
pub(crate) fn lower(world: &mut World) -> Vec<AssetDraft> {
    lower_as(world, SAVED_ID)
}

/// The same, as the scenario `id`.
pub(crate) fn lower_as(world: &mut World, id: &'static str) -> Vec<AssetDraft> {
    world
        .run_system_once(
            |context: Res<EditContext>,
             nodes: SectionNodes,
             q_objects: ObjectNodes,
             script: ScriptNodes,
             q_ships: Query<(Entity, &NodeId, &ShipNode, &Transform)>,
             q_settings: Query<&ScenarioNode>,
             catalogs: StationCatalogs| {
                let fleet = lower_fleet(&q_ships, &nodes);
                catalogs.with_stock(|stock| {
                    document_content(
                        &world_settings(&context, &q_settings),
                        id,
                        FileFacts::default(),
                        world_objects(
                            &context,
                            &q_objects,
                            Some(&crate::scenario::range_test_catalog()),
                        ),
                        &fleet,
                        world_script(&context, &script, Some(&crate::node::test_rocks())),
                        &TargetingSettings::default(),
                        stock,
                    )
                })
            },
        )
        .expect("the lowering runs")
}

/// A document the builder has not finished: one AI escort with nothing built
/// on it, and no ship they fly.
fn unflown_document(world: &mut World) -> Entity {
    let scenario = world
        .spawn((
            crate::node::ScenarioNode::default(),
            NodeId("scenario".to_string()),
            NextChildOrdinal::default(),
            Transform::default(),
        ))
        .id();
    world.spawn((
        ShipNode {
            name: "Escort".to_string(),
            driver: ShipDriver::Ai,
            ..default()
        },
        NodeId("ship_2".to_string()),
        NextChildOrdinal::default(),
        Transform::from_xyz(0.0, 0.0, -20.0),
        ChildOf(scenario),
    ));
    scenario
}

/// A world with the unfinished document in it and the context standing on it.
fn world_with_unflown_document() -> World {
    let mut world = World::new();
    let scenario = unflown_document(&mut world);
    world.insert_resource(EditContext {
        path: vec![scenario],
    });
    world
}

/// A save is the DOCUMENT, not a flight. Play hands the runtime a hull to sit
/// in when the builder has not made one, and writing that hull to the file
/// would give them back a ship node they never added.
#[test]
fn a_save_never_invents_the_player_ship_the_document_lacks() {
    let mut world = world_with_unflown_document();

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    let ids: Vec<&str> = lifted.ships.iter().map(|ship| ship.id.as_str()).collect();
    assert_eq!(
        ids,
        ["ship_2"],
        "only the ship the builder added comes back"
    );
    assert!(
        lifted
            .objects
            .iter()
            .all(|object| object.base.id != "player_spaceship"),
        "and no hull the editor invented for Play"
    );
}

/// What the builder authors ABOUT THE RANGE is part of the document, not a
/// constant the save writes over the top of them: the name, the blurb, the sky
/// and how bright it burns go out to the file and come back onto the root.
#[test]
fn the_range_settings_the_builder_authored_survive_the_file() {
    let mut world = world_with_document();
    let scenario = world.resource::<EditContext>().path[0];
    world.entity_mut(scenario).insert(ScenarioNode {
        name: "Ashfall Belt".to_string(),
        description: "A hot drift of slag.".to_string(),
        cubemap: AssetRef::from("base/textures/cubemap_alt_2.png"),
        skybox_brightness: 250.0,
    });

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    let settings = &lifted.settings;
    assert_eq!(settings.name, "Ashfall Belt");
    assert_eq!(settings.description, "A hot drift of slag.");
    assert_eq!(
        settings.cubemap.path(),
        Some("base/textures/cubemap_alt_2.png"),
        "the sky it was pointed at"
    );
    assert_eq!(
        settings.skybox_brightness, 250.0,
        "and how bright that sky comes up"
    );
}

/// A blank Add Ship is a decision not yet made. Play spawns nothing for it,
/// but the node is the builder's place in the work and the file has to hold it.
#[test]
fn a_ship_with_nothing_built_on_it_survives_the_file() {
    let mut world = world_with_unflown_document();

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    let ship = &lifted.ships[0];
    assert_eq!(ship.driver, ShipDriver::Ai);
    assert!(ship.sections.is_empty(), "still nothing built on it");
    assert_eq!(ship.pose.translation, Vec3::new(0.0, 0.0, -20.0));
}

/// A world with the fixture document in it and the context standing on it.
fn world_with_document() -> World {
    let mut world = World::new();
    let scenario = document(&mut world);
    let context = EditContext {
        path: vec![scenario],
    };
    world.insert_resource(context);
    world
}

/// The whole round trip in memory: what the editor holds, written as content,
/// read back, and holding the same things. This is the property the save was
/// built for - the document survives the file.
#[test]
fn a_document_survives_being_written_and_read_back() {
    let mut world = world_with_document();

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    assert_eq!(lifted.ships.len(), 1);
    let ship = &lifted.ships[0];
    assert_eq!(ship.id, "ship_1");
    assert_eq!(ship.driver, ShipDriver::Player);
    assert_eq!(ship.pose.translation, Vec3::new(12.0, 0.0, -4.0));
    assert_eq!(ship.style.as_deref(), Some("worn"));
    assert_eq!(ship.sections.len(), 1);
    assert_eq!(ship.sections[0].id, "hull_1");
    assert_eq!(ship.sections[0].position, Vec3::new(0.0, 0.0, 1.0));
    assert_eq!(
        ship.binds.get("hull_1"),
        Some(&vec![InputSource::from(KeyCode::KeyW)]),
        "the keys a section fires on ride the instance's input mapping"
    );

    let anchor = lifted
        .objects
        .iter()
        .find(|object| object.base.id == "anchor_4")
        .expect("the world's own object comes back");
    assert_eq!(
        anchor.base.position,
        Meters3::from_engine(Vec3::new(-30.0, 5.0, 0.0))
    );
    assert_eq!(anchor.base.name, "Rock");
}

/// The file holds each design ONCE. The instance that spawns it carries a
/// reference, so editing the design changes what every instance flies and the
/// RON never carries two copies of one hull.
#[test]
fn a_design_is_written_once_and_referenced() {
    let mut world = world_with_document();

    let items = lower(&mut world);

    let designs: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            AssetDraft::Ship(ship) => Some(ship.id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        designs,
        vec![design_id(SAVED_ID, "ship_1")],
        "one design, under its scenario and the node's id"
    );

    let Some(AssetDraft::Scenario(scenario)) = items
        .iter()
        .find(|item| matches!(item, AssetDraft::Scenario(_)))
    else {
        panic!("the file carries a scenario");
    };
    let hulls: Vec<&ShipDesignSource> = scenario
        .events
        .iter()
        .flat_map(|event| &event.actions)
        .filter_map(|action| match action {
            EventActionConfig::SpawnScenarioObject(object) => match &object.kind {
                ScenarioObjectKind::Spaceship(spawn) => Some(&spawn.design),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert!(
        hulls
            .iter()
            .all(|hull| matches!(hull, ShipDesignSource::Prototype { .. })),
        "every spawned ship references a design rather than carrying one"
    );
}

/// Save, load, save: the same bytes. A file that reordered or re-derived itself
/// would diff against itself on every write, which is the one thing a text save
/// format must not do.
#[test]
fn a_re_save_writes_the_same_bytes() {
    let mut world = world_with_document();
    let (first, read) = saved_and_read(&lower(&mut world));

    // The load, in full: a new document founded from the file's own contents.
    let lifted = lift_content(&read).expect("the file carries a range");
    let mut reloaded = World::new();
    let scenario = reloaded
        .spawn((
            crate::node::ScenarioNode::default(),
            NodeId("scenario".to_string()),
            NextChildOrdinal::default(),
            Transform::default(),
        ))
        .id();
    let context = EditContext {
        path: vec![scenario],
    };
    reloaded.insert_resource(context);
    fill_document(&mut reloaded, scenario, lifted);

    let (second, _) = saved_and_read(&lower(&mut reloaded));
    assert_eq!(
        second, first,
        "a document reloaded from a file re-saves to it"
    );
}

/// A load restores the id counters above every id the file already used, so the
/// next part placed cannot silently take the id of one that is already there.
#[test]
fn a_loaded_document_mints_ids_above_the_ones_it_read() {
    let mut world = world_with_document();
    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    let mut reloaded = World::new();
    let scenario = reloaded
        .spawn((
            crate::node::ScenarioNode::default(),
            NodeId("scenario".to_string()),
            NextChildOrdinal::default(),
            Transform::default(),
        ))
        .id();
    let context = EditContext {
        path: vec![scenario],
    };
    reloaded.insert_resource(context);
    fill_document(&mut reloaded, scenario, lifted);

    assert_eq!(
        reloaded
            .entity(scenario)
            .get::<NextChildOrdinal>()
            .map(|n| n.0),
        Some(4),
        "the world's counter resumes above 'anchor_4'"
    );
    let ship = reloaded
        .query::<(Entity, &NodeId)>()
        .iter(&reloaded)
        .find(|(_, id)| id.0 == "ship_1")
        .map(|(entity, _)| entity)
        .expect("the ship came back");
    assert_eq!(
        reloaded.entity(ship).get::<NextChildOrdinal>().map(|n| n.0),
        Some(1),
        "and the ship's resumes above 'hull_1'"
    );

    reloaded
        .run_system_once(
            move |mut commands: Commands, mut ordinals: Query<&mut NextChildOrdinal>| {
                for (id, x) in [("base/hull", 1.0), ("other/hull", 2.0)] {
                    let part = SectionConfig {
                        base: BaseSectionConfig {
                            id: id.to_string(),
                            ..default()
                        },
                        kind: SectionKind::Hull(HullSectionConfig::default()),
                    };
                    spawn_section_node(
                        &mut commands,
                        &mut ordinals,
                        ship,
                        &part,
                        Transform::from_xyz(x, 0.0, 1.0),
                        vec![],
                    );
                }
            },
        )
        .unwrap();
    let (_, read) = saved_and_read(&lower(&mut reloaded));
    let round_trip = lift_content(&read).expect("the file carries the extended hull");
    let saved = &round_trip.ships[0];
    let original = &saved.sections[0];
    assert_eq!(original.id, "hull_1");
    assert_eq!(original.position, Vec3::Z);
    assert_eq!(original.source.prototype_id(), "base/light_hull_section");
    assert_eq!(
        saved.binds.get("hull_1"),
        Some(&vec![InputSource::from(KeyCode::KeyW)])
    );
    assert_eq!(saved.sections.len(), 3);
    for (placed, (id, prototype, x)) in saved.sections[1..]
        .iter()
        .zip([("hull_2", "base/hull", 1.0), ("hull_3", "other/hull", 2.0)])
    {
        assert_eq!(placed.id, id);
        assert!(matches!(&placed.source, SectionSource::Prototype { id, .. } if id == prototype));
        assert_eq!(placed.position, Vec3::new(x, 0.0, 1.0));
        assert_eq!(placed.rotation, Quat::IDENTITY);
    }
    let design = ShipDesign {
        sections: saved.sections.clone(),
        ..default()
    };
    assert!(nova_scenario::prelude::section_id_errors(&design).is_empty());
}

/// Editing a design does not touch the instances that stand on it (the Godot
/// #67884 lesson, in the shape this format takes).
///
/// The lesson there was inherited scenes drifting: an instance quietly kept a
/// copy of a field the source had moved on from. This format has no room for
/// that drift, and the test says so by diffing two lowerings of the same
/// document: the DESIGN changed, and the instance's bytes did not, because an
/// instance holds a reference, a pose and its controller - never a copy.
#[test]
fn editing_a_design_leaves_its_instances_untouched() {
    let mut world = world_with_document();
    let before = lower(&mut world);

    let mut sections = world.query::<&mut SectionNode>();
    for mut section in sections.query_mut(&mut world) {
        section.source = SectionSource::prototype("base/reinforced_hull_section");
    }
    let after = lower(&mut world);

    let design = |items: &[AssetDraft]| {
        items
            .iter()
            .find_map(|item| match item {
                AssetDraft::Ship(ship) => Some(AssetDraft::Ship(ship.clone()).to_json()),
                _ => None,
            })
            .expect("the file carries the design")
            .expect("a design serialises")
    };
    let range = |items: &[AssetDraft]| {
        items
            .iter()
            .find_map(|item| match item {
                AssetDraft::Scenario(range) => Some(AssetDraft::Scenario(range.clone()).to_json()),
                _ => None,
            })
            .expect("the file carries the range")
            .expect("a range serialises")
    };

    assert_ne!(
        design(&before),
        design(&after),
        "the edit landed on the design"
    );
    assert_eq!(
        range(&before),
        range(&after),
        "an instance names its design and carries no copy of it, so the range \
         is identical across an edit to the design it points at"
    );
}

/// The objective set of the worked example, as the editor holds it: a
/// handler that retires, scoped to the ship the document flies, that posts an
/// objective and declares the outcome.
///
/// The ship is named by the id the RANGE gives it - the flown hull spawns as
/// `player_spaceship` however its node is called - which is the id the
/// inspector's picker offers and the one the drop below is judged against.
fn authored_script(id: &str) -> Vec<ScenarioEventConfig> {
    vec![ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnDestroyed,
        once: Some("start".into()),
        filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
            id: Some(id.to_string()),
            ..default()
        })],
        actions: vec![
            EventActionConfig::Objective(ObjectiveActionConfig::new("kill", "Destroy the escort")),
            EventActionConfig::Outcome(OutcomeActionConfig::new(
                ScenarioOutcomeKind::Victory,
                "Escort down",
            )),
        ],
    }]
}

/// A document holding the authored script, lifted into nodes the way an opened
/// file arrives.
fn world_with_script(id: &str) -> World {
    let mut world = world_with_document();
    let scenario = world
        .query_filtered::<Entity, With<crate::node::ScenarioNode>>()
        .single(&world)
        .expect("one scenario node");
    {
        let mut commands = world.commands();
        crate::event::lift(&mut commands, scenario, authored_script(id));
    }
    world.flush();
    world
}

/// The SCRIPT survives the file, objectives and outcome included: the same
/// property the layout has, for the half of the document the editor learned to
/// author last.
///
/// Through the nodes both ways - lifted in, lowered out - because that is what
/// a builder's save actually is: the tree, written down.
#[test]
fn a_script_the_editor_wrote_survives_the_file() {
    let mut world = world_with_script("player_spaceship");

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    assert_eq!(
        lifted.script.len(),
        1,
        "the derived layout handler is the world, not the script"
    );
    assert_eq!(
        format!("{:?}", lifted.script[0]),
        format!("{:?}", authored_script("player_spaceship")[0]),
        "the handler comes back as it was authored"
    );
}

/// A handler naming an id the document does not spawn does not reach the file.
///
/// The loader REFUSES a scenario over a dangling reference, so the lowering
/// drops the handler rather than writing a range that cannot be opened - which
/// is why the panel paints that row as a fault while it is still being typed.
#[test]
fn a_handler_naming_nothing_the_document_spawns_is_dropped() {
    let mut world = world_with_script("ship_9");

    let lifted = lift_content(&lower(&mut world)).expect("the file carries a range");

    assert!(
        lifted.script.is_empty(),
        "nothing in the document is called ship_9: {:?}",
        lifted.script
    );
}

/// And a retry the builder buried inside a scene is still a retry.
///
/// The rename walks the action tree with [`EventActionConfig::walk_mut`],
/// which is the one place a nesting arm is declared. A hand-rolled match over
/// the top level would leave this id naming a save slot that Play never lowers
/// into, and the range would refuse to start - on the one document whose
/// author took the trouble to write a cutscene.
#[test]
fn a_retry_inside_a_scene_is_renamed_like_any_other() {
    let items = vec![scenario(vec![EventActionConfig::Cinematic(
        CinematicActionConfig {
            key: "wake".to_string(),
            skippable: true,
            steps: vec![SequenceStepConfig {
                actions: vec![EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: SAVED_ID.to_string(),
                    linger: true,
                    delay: None,
                })],
                ..default()
            }],
        },
    )])];

    let lifted = lift_content(&items).expect("the file carries a scenario");

    let EventActionConfig::Cinematic(scene) = &lifted.script[0].actions[0] else {
        panic!(
            "the scene survives the lift: {:?}",
            lifted.script[0].actions
        );
    };
    let EventActionConfig::NextScenario(retry) = &scene.steps[0].actions[0] else {
        panic!("the retry survives the lift: {:?}", scene.steps[0].actions);
    };
    assert_eq!(
        retry.scenario_id,
        crate::scenario::SANDBOX_ID,
        "a retry one level down kept the saved id"
    );
}

/// A tuned prototype instance reaches the FILE as a patch on the reference.
///
/// The saved output is the point: what the editor writes is what a hand
/// authored mod writes, the part is still named, and a later change to that
/// part still reaches every field this placement left alone.
#[test]
fn a_tuned_section_is_saved_as_a_patch_on_the_part_it_names() {
    let mut world = world_with_document();
    let section = world
        .query_filtered::<Entity, With<SectionNode>>()
        .single(&world)
        .expect("the document's one section");
    world
        .get_mut::<SectionNode>(section)
        .expect("the section")
        .source = SectionSource::Prototype {
        id: "base/light_hull_section".to_string(),
        patch: SectionConfigPatch {
            health: Some(250.0),
            ..default()
        },
    };

    let (saved, read) = saved_and_read(&lower(&mut world));

    assert!(
        saved.contains("section_patches = { hull_1 = { config = { integrity = 250 } } }"),
        "the delta is written beside the id, not baked into a copy: {saved}"
    );
    let lifted = lift_content(&read).expect("the file carries a range");
    let SectionSource::Prototype { id, patch } = &lifted.ships[0].sections[0].source else {
        panic!(
            "it comes back a reference: {:?}",
            lifted.ships[0].sections[0]
        );
    };
    assert_eq!(id, "base/light_hull_section");
    assert_eq!(patch.health, Some(250.0));
}

/// A ship marked as a station is saved as a STATION: the range spawns a
/// station that holds its hull inline, no catalog design is written, and Open
/// brings the node back marked, with the driver its life implies.
#[test]
fn a_ship_marked_as_a_station_is_saved_as_one_and_opens_marked() {
    let mut world = world_with_document();
    let scenario = world.resource::<EditContext>().path[0];
    let station = world
        .spawn((
            ShipNode {
                name: "Outpost".to_string(),
                driver: ShipDriver::Ai,
                allegiance: Some(Allegiance::Neutral),
                station: true,
                ..default()
            },
            NodeId("ship_5".to_string()),
            NextChildOrdinal::default(),
            Transform::from_xyz(40.0, 0.0, 0.0),
            ChildOf(scenario),
        ))
        .id();
    world.spawn((
        SectionNode {
            source: SectionSource::prototype("base/light_hull_section"),
            binds: vec![],
        },
        NodeId("hull_1".to_string()),
        Transform::default(),
        ChildOf(station),
    ));

    let items = lower(&mut world);

    let spawns_inline = items.iter().any(|item| match item {
        AssetDraft::Scenario(scenario) => scenario
            .events
            .iter()
            .flat_map(|event| &event.actions)
            .any(|action| {
                matches!(
                    action,
                    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                        base,
                        kind: ScenarioObjectKind::Station(StationConfig {
                            design: StationDesignSource::Inline(_),
                            ..
                        }),
                    }) if base.id == "ship_5"
                )
            }),
        _ => false,
    });
    assert!(spawns_inline, "the range spawns the station with its hull");
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, AssetDraft::Station(_))
                || matches!(item, AssetDraft::Ship(ship) if ship.id.as_str() == design_id(SAVED_ID, "ship_5"))),
        "and writes no catalog design for it"
    );
    let lifted = lift_content(&items).expect("the file carries a range");
    let ship = lifted
        .ships
        .iter()
        .find(|ship| ship.id == "ship_5")
        .expect("the station comes back as a ship node");
    assert!(ship.station, "marked as a station");
    assert_eq!(ship.driver, ShipDriver::Ai, "a living station");
    assert_eq!(ship.name, "Outpost");
    assert_eq!(ship.sections.len(), 1, "with the hull it was built from");
}

/// Two ranges built apart both mint `ship_1`. The merge overlays ships
/// last-wins by id, so the bare id gave the first range the second one's hull.
#[test]
fn two_saves_with_the_same_ship_ids_do_not_collide() {
    let first = lower_as(&mut world_with_document(), "editor_first");
    let second = lower_as(&mut world_with_document(), "editor_second");

    let outcome = nova_assets::merge_draft_bundles([first.iter(), second.iter()]);

    assert_eq!(outcome.ships.len(), 2, "each range keeps its own hull");
}
