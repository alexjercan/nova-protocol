//! Tests for the Factions pane: which civilizations it lists, the Ceasefire
//! section's states, and the Ceasefire payment on the live tree.

use bevy::ui::{ComputedNode, InteractionDisabled, UiGlobalTransform};
use nova_events::prelude::CreditChangeCauseType;
use nova_gameplay::prelude::*;
use nova_sound::prelude::UiSfx;
use nova_ui::{prelude::VerbGate, theme::UiColorType, widget::ThemedText};
use nova_world_base::prelude::{
    ceasefire_cr, civilization_relation, seeded_relation, CivilizationField, CivilizationStatusType,
};

use super::*;
use crate::{
    icons::InterfaceIcons,
    pointer_rig::{click_at, hear_ui_cues, pane_pointer_rig, settle, take_cues, PanePointerRig},
};

/// A living civilization with a living neighbour its own seed drew Enemy,
/// and that Enemy's Ceasefire price.
fn civilization_with_enemy_neighbour() -> (CivilizationId, CivilizationId, u32) {
    for seed in 0..64u32 {
        let field = CivilizationField::new(seed);
        for x in -2..=2i32 {
            for y in -2..=2i32 {
                for z in -2..=2i32 {
                    let node = [x, y, z];
                    let civilization = field.civilization(node);
                    if civilization.status != CivilizationStatusType::Living
                        || civilization.relation == RelationType::Enemy
                    {
                        continue;
                    }
                    let Some(enemy) = field
                        .neighbours(node)
                        .into_iter()
                        .find(|neighbour| neighbour.relation == RelationType::Enemy)
                    else {
                        continue;
                    };
                    let price = u32::try_from(ceasefire_cr(&enemy.id))
                        .expect("CEASEFIRE_CR's ends fit a balance");
                    return (civilization.id, enemy.id, price);
                }
            }
        }
    }
    panic!("no seed in [0, 64) holds a living civilization with a living Enemy neighbour");
}

/// The first civilization on seed 0 the seed draws `relation`.
fn seeded(relation: RelationType) -> CivilizationId {
    (0..64)
        .map(|x| CivilizationId {
            world_seed: 0,
            node: [x, 0, 0],
        })
        .find(|civilization| seeded_relation(civilization) == relation)
        .expect("seed 0 draws every relation within 64 nodes")
}

/// The rows the table gives at `now` with `own_credits`.
fn rows(relations: &CivilizationRelations, now: f64, own_credits: u32) -> Vec<FactionRow> {
    FactionsFacts {
        relations,
        now,
        own_credits,
    }
    .rows()
}

fn row_of(rows: &[FactionRow], civilization: CivilizationId) -> &FactionRow {
    rows.iter()
        .find(|row| row.civilization == civilization)
        .unwrap_or_else(|| panic!("{} has a row", civilization.name()))
}

/// The table lists a civilization with a relation record and the keeper of a
/// living station the player found, and nothing else: not a neighbour the
/// player never met.
#[test]
fn the_table_lists_met_civilizations_only() {
    let (keeper, enemy, _) = civilization_with_enemy_neighbour();
    let recorded = seeded(RelationType::Neutral);
    let mut relations = CivilizationRelations::default();
    relations.meet(keeper);
    relations.provoke(recorded, RelationType::Neutral, 0.0);

    let listed: Vec<CivilizationId> = rows(&relations, 0.0, 0)
        .into_iter()
        .map(|row| row.civilization)
        .collect();
    let mut want = vec![keeper, recorded];
    want.sort();
    assert_eq!(listed, want, "met civilizations only, in id order");
    assert!(
        !listed.contains(&enemy),
        "a neighbour of a met civilization is not met"
    );
}

/// A civilization met only by a provocation stays on the table after the
/// window closes and its relation record is dropped.
#[test]
fn a_civilization_met_by_a_provocation_stays_listed_after_the_window() {
    let provoked = seeded(RelationType::Neutral);
    let mut relations = CivilizationRelations::default();
    relations.provoke(provoked, RelationType::Neutral, 0.0);
    relations.expire(PROVOKED_WINDOW_SECONDS, |_| RelationType::Neutral);

    let listed: Vec<CivilizationId> = rows(&relations, PROVOKED_WINDOW_SECONDS, 0)
        .into_iter()
        .map(|row| row.civilization)
        .collect();
    assert_eq!(listed, [provoked], "met stays met");
}

/// The Ceasefire section's three states: the price in hand, short, and not
/// Enemy. No dock or station enters it.
#[test]
fn the_ceasefire_section_reads_each_of_its_three_states() {
    let (keeper, enemy, price) = civilization_with_enemy_neighbour();
    let mut relations = CivilizationRelations::default();
    relations.meet(keeper);
    relations.meet(enemy);
    let ceasefire = |credits: u32| {
        row_of(&rows(&relations, 0.0, credits), enemy)
            .ceasefire
            .clone()
            .expect("a table Enemy has a Ceasefire")
    };

    // The price in hand: ready.
    let ready = ceasefire(price);
    assert_eq!(ready.price, price);
    assert!(!ready.short);
    assert_eq!(ready.gate, VerbGate::Ready);

    // One short: short, disabled.
    let short = ceasefire(price - 1);
    assert!(short.short);
    assert_eq!(short.gate, VerbGate::Disabled);

    // Not Enemy: no Ceasefire.
    assert_eq!(
        row_of(&rows(&relations, 0.0, price), keeper).ceasefire,
        None
    );
}

/// A provoked Neutral reads Enemy with the provocation's time left in Clears
/// and filters and sorts as Enemy, but its table relation is Neutral, so it
/// has no Ceasefire: it clears on its own.
#[test]
fn a_provoked_neutral_reads_enemy_with_no_ceasefire() {
    let neutral = seeded(RelationType::Neutral);
    let mut relations = CivilizationRelations::default();
    relations.provoke(neutral, RelationType::Neutral, 100.0);
    let rows = rows(&relations, 160.0, u32::MAX);
    let row = row_of(&rows, neutral);
    assert_eq!(
        row.relation,
        RelationType::Enemy,
        "a live provocation reads Enemy"
    );
    for (filter, shown) in [(RelationType::Enemy, 1), (RelationType::Neutral, 0)] {
        assert_eq!(
            shown_rows(&rows, FactionsFilter(Some(filter)), None).len(),
            shown,
            "the filter reads the effective relation"
        );
    }
    assert_eq!(
        row.clears,
        ClearsType::Left((PROVOKED_WINDOW_SECONDS - 60.0) as u64)
    );
    assert_eq!(row.ceasefire, None, "a provoked Neutral has no Ceasefire");
    assert_eq!(
        civilization_relation(&relations, &neutral, 160.0).table,
        RelationType::Neutral,
        "the provocation writes no table relation"
    );
}

/// A seeded Enemy never clears; one the player's offences made clears on the
/// decay.
#[test]
fn clears_reads_never_for_a_seeded_enemy_and_the_decay_for_a_made_one() {
    let (_, enemy, _) = civilization_with_enemy_neighbour();
    let neutral = seeded(RelationType::Neutral);
    let mut relations = CivilizationRelations::default();
    relations.set(enemy, RelationType::Enemy, RelationType::Enemy, 0.0);
    relations.set(neutral, RelationType::Neutral, RelationType::Enemy, 10.0);
    let rows = rows(&relations, 70.0, 0);
    assert_eq!(row_of(&rows, neutral).clears, ClearsType::Left(7_140));
    let mut seeded_only = CivilizationRelations::default();
    seeded_only.provoke(enemy, RelationType::Enemy, 0.0);
    let rows = self::rows(&seeded_only, 0.0, 0);
    assert_eq!(row_of(&rows, enemy).clears, ClearsType::Never);
}

/// The Relation filter changes rows only: every row it shows is the same
/// row the table shows under All.
#[test]
fn the_relation_filter_only_filters_rows() {
    let (keeper, enemy, _) = civilization_with_enemy_neighbour();
    let mut relations = CivilizationRelations::default();
    relations.meet(keeper);
    relations.meet(enemy);
    let all = rows(&relations, 0.0, 0);
    assert_eq!(all.len(), 2);
    for (relation, _) in FactionsFilter::OPTIONS {
        let shown = shown_rows(&all, FactionsFilter(relation), None);
        assert!(shown.iter().all(|row| all.contains(row)));
        assert_eq!(
            shown.len(),
            all.iter()
                .filter(|row| relation.is_none_or(|relation| row.relation == relation))
                .count()
        );
    }
}

/// The table relation `civilization` reads in the rig's table.
fn table_relation(rig: &PanePointerRig, civilization: CivilizationId) -> RelationType {
    let relations = rig.app.world().resource::<CivilizationRelations>();
    let now = rig.app.world().resource::<WorldClock>().play_seconds;
    civilization_relation(relations, &civilization, now).table
}

/// The laid-out border box of a node in window space.
fn rig_rect(rig: &PanePointerRig, entity: Entity) -> Rect {
    let world = rig.app.world();
    let node = world
        .get::<ComputedNode>(entity)
        .unwrap_or_else(|| panic!("{entity:?} never reached UI layout"));
    let xf = world
        .get::<UiGlobalTransform>(entity)
        .unwrap_or_else(|| panic!("{entity:?} has no UI transform"));
    Rect::from_center_size(xf.translation, node.size())
}

/// The entity named `name`.
fn named(rig: &mut PanePointerRig, name: &str) -> Entity {
    let world = rig.app.world_mut();
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
        .unwrap_or_else(|| panic!("{name} spawned"))
}

/// The Ceasefire button pays the price from an undocked ship with no station
/// in the world, and each result plays one cue: with the balance short, the
/// button is disabled, the price reads red, and a Ceasefire command is
/// refused with one deny buzz and moves nothing; with the price in hand, a
/// click takes it from the ship once, reports one Ceasefire credit change,
/// returns the civilization to Neutral and clicks once.
#[test]
fn the_ceasefire_pays_undocked_with_no_station() {
    let (civilization, enemy, price) = civilization_with_enemy_neighbour();
    assert!(
        price > 0,
        "a price of nothing has no short balance to refuse"
    );

    let mut rig = pane_pointer_rig();
    let app = &mut rig.app;
    // The kit's gate and short-tone reconcilers.
    app.add_plugins(nova_ui::NovaUiPlugin);
    app.insert_resource(InterfaceIcons::blank());
    app.init_resource::<FactionsRuntime>();
    app.init_resource::<WorldClock>();
    app.init_resource::<CivilizationRelations>();
    app.add_message::<CeasefireCommand>();
    app.add_systems(
        Update,
        (
            apply_ceasefire_commands,
            update_factions_view,
            play_factions_cue,
        )
            .chain(),
    );
    hear_ui_cues(app);
    #[derive(Resource, Default)]
    struct RelationSteps(Vec<RelationStep>);
    app.init_resource::<RelationSteps>();
    app.add_observer(
        |changed: On<RelationChanged>, mut steps: ResMut<RelationSteps>| {
            steps.0.push(changed.0);
        },
    );

    {
        let mut relations = app.world_mut().resource_mut::<CivilizationRelations>();
        relations.meet(civilization);
        relations.meet(enemy);
    }
    app.world_mut().resource_mut::<FactionsRuntime>().picked = Some(enemy);

    let content = rig.content_root;
    app.world_mut()
        .commands()
        .entity(content)
        .with_children(factions_body);

    let player = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            GlobalTransform::default(),
            Name::new("NOVA"),
            ShipCredits(price),
            ShipInventoryReports::default(),
        ))
        .id();
    settle(&mut rig.app);

    // The detail is rebuilt whenever what it shows changes, so the button is
    // looked up again after each change, and scrolled into the panel.
    let button = |rig: &mut PanePointerRig| {
        let button = named(rig, FACTIONS_CEASEFIRE_BUTTON);
        let panel = named(rig, FACTIONS_DETAIL);
        let (at, room) = (rig_rect(rig, button), rig_rect(rig, panel));
        if at.max.y > room.max.y {
            rig.app
                .world_mut()
                .get_mut::<ScrollPosition>(panel)
                .unwrap()
                .y += at.max.y - room.max.y + 8.0;
            settle(&mut rig.app);
        }
        named(rig, FACTIONS_CEASEFIRE_BUTTON)
    };
    let gate = |rig: &mut PanePointerRig| {
        let button = button(rig);
        let world = rig.app.world();
        (
            world.get::<Node>(button).unwrap().display,
            world.get::<InteractionDisabled>(button).is_some(),
        )
    };
    let credits = |rig: &PanePointerRig, entity: Entity| {
        rig.app.world().get::<ShipCredits>(entity).unwrap().0
    };
    let ceasefire_reports = |rig: &PanePointerRig, entity: Entity| {
        rig.app
            .world()
            .get::<ShipInventoryReports>(entity)
            .unwrap()
            .0
            .iter()
            .filter(|report| {
                matches!(
                    report,
                    ShipInventoryReport::CreditsChanged {
                        cause: CreditChangeCauseType::Ceasefire,
                        ..
                    }
                )
            })
            .count()
    };
    let price_tone = |rig: &mut PanePointerRig| {
        let price = named(rig, FACTIONS_CEASEFIRE_PRICE);
        rig.app.world().get::<ThemedText>(price).unwrap().color
    };
    assert!(take_cues(&mut rig.app).is_empty(), "the rig starts silent");

    assert_eq!(
        gate(&mut rig),
        (Display::Flex, false),
        "undocked with the price in hand: the button is live"
    );

    // With the balance one short, the button is disabled with the price in
    // red, and a Ceasefire command raised past it is refused.
    rig.app
        .world_mut()
        .get_mut::<ShipCredits>(player)
        .unwrap()
        .0 = price - 1;
    settle(&mut rig.app);
    assert_eq!(
        gate(&mut rig),
        (Display::Flex, true),
        "a short balance disables the button"
    );
    assert_eq!(
        price_tone(&mut rig),
        UiColorType::Danger,
        "a short balance paints the price red"
    );
    take_cues(&mut rig.app);
    rig.app.world_mut().write_message(CeasefireCommand {
        civilization: enemy,
    });
    rig.app.update();
    assert_eq!(
        take_cues(&mut rig.app),
        [UiSfx::EditorDeny],
        "a refusal buzzes once"
    );
    settle(&mut rig.app);
    assert!(
        take_cues(&mut rig.app).is_empty(),
        "the refusal's buzz plays once"
    );
    assert_eq!(
        credits(&rig, player),
        price - 1,
        "a refusal moves no credits"
    );
    assert_eq!(
        ceasefire_reports(&rig, player),
        0,
        "a refusal reports no change"
    );
    assert_eq!(
        table_relation(&rig, enemy),
        RelationType::Enemy,
        "a refusal ends no war"
    );

    rig.app
        .world_mut()
        .get_mut::<ShipCredits>(player)
        .unwrap()
        .0 = price;
    settle(&mut rig.app);
    assert_eq!(
        gate(&mut rig),
        (Display::Flex, false),
        "the price in hand again: the button is live"
    );
    assert_ne!(
        price_tone(&mut rig),
        UiColorType::Danger,
        "the price in hand: the price no longer reads red"
    );
    take_cues(&mut rig.app);

    let button = button(&mut rig);
    let at = rig_rect(&rig, button).center();
    click_at(&mut rig, at);
    settle(&mut rig.app);

    assert_eq!(credits(&rig, player), 0, "the ship pays the whole price");
    assert_eq!(
        ceasefire_reports(&rig, player),
        1,
        "the ship carries one Ceasefire credit change"
    );
    assert_eq!(
        table_relation(&rig, enemy),
        RelationType::Neutral,
        "the civilization reads Neutral after the Ceasefire"
    );
    assert_eq!(
        rig.app.world().resource::<RelationSteps>().0,
        [RelationStep {
            civilization: enemy,
            from: RelationType::Enemy,
            to: RelationType::Neutral,
        }],
        "the Ceasefire raises one relation step and the refusals before it none"
    );
    assert_eq!(
        take_cues(&mut rig.app),
        [UiSfx::MenuFocus, UiSfx::MenuSelect],
        "the pointer's hover tick, then one Ceasefire click: the press is silent"
    );
    settle(&mut rig.app);
    assert!(
        take_cues(&mut rig.app).is_empty(),
        "the Ceasefire's click plays once"
    );
    assert_eq!(
        rig.app.world().resource::<FactionsRuntime>().picked,
        Some(enemy),
        "the row stays picked with its new tag"
    );
    assert!(
        rig.app
            .world_mut()
            .query::<&Name>()
            .iter(rig.app.world())
            .all(|name| name.as_str() != FACTIONS_CEASEFIRE),
        "a Neutral has no Ceasefire section"
    );
}
