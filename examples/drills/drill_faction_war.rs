//! drill_faction_war: the relations of a whole neighbourhood of civilizations
//! driven up and down, and who shoots whom because of it.
//!
//! The table is moved three ways: by the scenario's own request, by hulls the
//! player takes out, whose third turns a civilization and moves its friends
//! and rivals with it, and by the money that ends a war. Then pairs of armed
//! pickets of real civilizations are set beside each other and beside the
//! player: the edge between two civilizations, and nothing else, decides
//! which pair fights. What it is after is a step that is lost or made twice,
//! a hull on the wrong side, a calm pair that opens fire and a war that never
//! starts. The pickets are staged: the drill gives each of them the market a
//! generated ship of its civilization carries.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::factions::prelude::CeasefireCommand, prelude::*};

/// The armed hull every staged ship flies.
const PICKET: &str = "base/patrol_picket";
/// Hulls that turn a civilization.
const TAKEN: u32 = 3;
/// Seconds one bout lasts.
const BOUT: f32 = 16.0;
/// The gap of a pair, inside the engage range of a pilot.
const GAP: Meters = Meters(1_000.0);
const PURSE: u32 = 100_000;
/// How many times its health the player's ship gets.
const TOUGH: f32 = 1_000.0;

/// The living civilizations round the origin and the edges between them.
#[derive(Resource, Default)]
struct Neighbourhood {
    living: Vec<CivilizationId>,
    enemies: Vec<[CivilizationId; 2]>,
    calm: Vec<[CivilizationId; 2]>,
}

/// Three hulls of one civilization that are to be taken out.
struct Raid {
    civilization: CivilizationId,
    /// The table relation of it and its neighbours when the raid began.
    before: BTreeMap<CivilizationId, RelationType>,
    steps: u32,
    age: u32,
}

/// One bout of two pickets.
struct Bout {
    ids: [String; 2],
    civilizations: [CivilizationId; 2],
    /// Whether the two are to fight each other, and whether they are to fight
    /// the player.
    each_other: bool,
    the_player: bool,
    landed: bool,
    hits: u32,
    hits_on_player: u32,
    aims: BTreeSet<usize>,
}

/// What the run counted.
#[derive(Resource, Default)]
struct War {
    /// The steps the game told of.
    changes: u32,
    requests: u32,
    /// Changes the requests had to make.
    due: u32,
    sides_read: u32,
    raid: Option<Raid>,
    raids: u32,
    spread: u32,
    poor: u32,
    peace: u32,
    paid: u64,
    bout: Option<Bout>,
    /// Bouts that were to fight, those that did, and their hits.
    fights: (u32, u32, u32),
    /// Bouts that were to stay calm, those that did not.
    calm: (u32, u32),
    /// Bouts that were to come for the player, those that did.
    hunts: (u32, u32),
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_faction_war",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/military",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<War>();
        app.init_resource::<Neighbourhood>();
        app.add_observer(|_: On<RelationChanged>, mut war: ResMut<War>| war.changes += 1);
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("the table by request", 50.0, |world, beat| {
        if beat.every(0.25) {
            ask_for_a_relation(world, beat.count(0.25));
        }
    })
    .enter(|world| {
        // The station turns on its guest here, and no pilot comes for a hull
        // that is beaten already.
        if let Some(player) = the_player(world) {
            kit::toughen(world, player, TOUGH);
        }
        read_the_neighbourhood(world);
    })
    .check("every request moves one civilization once", |world| {
        let war = world.resource::<War>();
        kit::claim(
            war.due >= 100 && war.changes == war.due && war.faults.is_empty(),
            format!(
                "{} requests, {} changes due, {} told of, faults {:?}",
                war.requests, war.due, war.changes, war.faults
            ),
        )
    })
    .check("the hulls fly the side of the table", |world| {
        let war = world.resource::<War>();
        kit::claim(
            war.sides_read >= 50,
            format!("{} sides of live hulls read, all right", war.sides_read),
        )
    })
    .act("hulls taken", 80.0, |world, beat| {
        if beat.every(0.5) {
            raid_step(world, beat.count(0.5));
        }
    })
    .enter(|world| {
        let mut war = world.resource_mut::<War>();
        war.faults.clear();
        kit::go_to_open_space(world);
    })
    .check("the third hull turns its civilization", |world| {
        let war = world.resource::<War>();
        kit::claim(
            war.raids >= 10 && war.spread >= 5 && war.faults.is_empty(),
            format!(
                "{} raids of {TAKEN} hulls, {} neighbours moved with them, faults {:?}",
                war.raids, war.spread, war.faults
            ),
        )
    })
    .act("peace bought", 35.0, |world, beat| {
        if beat.every(0.5) {
            buy_peace(world, beat.count(0.5));
        }
    })
    .enter(|world| {
        world.resource_mut::<War>().faults.clear();
        clear_the_stage(world);
    })
    .check("a ceasefire costs its price and ends the war", |world| {
        let war = world.resource::<War>();
        kit::claim(
            war.peace >= 15 && war.poor >= 5 && war.faults.is_empty(),
            format!(
                "{} wars ended for {} cr, {} refused to an empty purse, faults {:?}",
                war.peace, war.paid, war.poor, war.faults
            ),
        )
    })
    .act("who shoots whom", 8.0 * BOUT, |world, beat| {
        if beat.every(BOUT) {
            close_the_bout(world);
            open_a_bout(world, beat.count(BOUT));
        }
        watch_the_bout(world);
    })
    .enter(|world| {
        world.resource_mut::<War>().faults.clear();
        kit::go_to_open_space(world);
    })
    .check("hostile civilizations fight each other", |world| {
        close_the_bout(world);
        let (asked, fought, hits) = world.resource::<War>().fights;
        kit::claim(
            asked >= 3 && fought == asked && hits >= 10,
            format!("{fought} of {asked} hostile pairs fought, {hits} hits landed"),
        )
    })
    .check("a calm pair holds its fire", |world| {
        let (asked, broken) = world.resource::<War>().calm;
        kit::claim(
            asked >= 3 && broken == 0,
            format!("{broken} of {asked} calm pairs opened fire"),
        )
    })
    .check("only an enemy comes for the player", |world| {
        let war = world.resource::<War>();
        let (asked, came) = war.hunts;
        kit::claim(
            asked >= 2 && came == asked && war.faults.is_empty(),
            format!(
                "{came} of {asked} enemy pairs hit the player, faults {:?}",
                war.faults
            ),
        )
    })
    .hold("the guns go quiet", 15.0)
    .enter(clear_the_stage)
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn table(world: &World, civilization: CivilizationId) -> RelationType {
    world
        .resource::<CivilizationRelations>()
        .relation(&civilization, seeded_relation(&civilization))
}

fn read_the_neighbourhood(world: &mut World) {
    let field = CivilizationField::new(DRILL_SEED);
    let mut found = Neighbourhood::default();
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -1..=1 {
                let civilization = field.civilization([x, y, z]);
                if civilization.status == CivilizationStatusType::Living {
                    found.living.push(civilization.id);
                }
            }
        }
    }
    for civilization in &found.living {
        for other in field.neighbours(civilization.node) {
            if civilization.node >= other.id.node {
                continue;
            }
            let pair = [*civilization, other.id];
            match field.edge(civilization.node, other.id.node) {
                Some(RelationType::Enemy) => found.enemies.push(pair),
                Some(_) => found.calm.push(pair),
                None => {}
            }
        }
    }
    mark(
        world,
        format!(
            "{} living civilizations, {} hostile pairs, {} calm ones",
            found.living.len(),
            found.enemies.len(),
            found.calm.len()
        ),
    );
    world.insert_resource(found);
    // Requests are counted against the changes from here on.
    world.resource_mut::<War>().changes = 0;
}

/// Ask for one relation, and read the table and the live hulls after it.
fn ask_for_a_relation(world: &mut World, n: u32) {
    read_the_sides(world);
    let living = &world.resource::<Neighbourhood>().living;
    let Some(civilization) = living.get(n as usize % living.len().max(1)).copied() else {
        return;
    };
    let wanted = match kit::dice(n, 1) {
        roll if roll < 0.33 => RelationType::Ally,
        roll if roll < 0.66 => RelationType::Neutral,
        _ => RelationType::Enemy,
    };
    let others: Vec<(CivilizationId, RelationType)> = living
        .iter()
        .filter(|other| **other != civilization)
        .map(|other| (*other, table(world, *other)))
        .collect();
    let before = table(world, civilization);
    world.trigger(SetRelationRequest {
        civilization,
        relation: wanted,
    });
    world.flush();
    let after = table(world, civilization);
    let strays = others
        .iter()
        .filter(|(other, held)| table(world, *other) != *held)
        .count();
    let mut war = world.resource_mut::<War>();
    war.requests += 1;
    war.due += u32::from(before != wanted);
    if after != wanted || strays > 0 {
        war.faults.push(format!(
            "{} asked to {wanted:?} is {after:?}, {strays} others moved",
            civilization.name()
        ));
    }
}

/// Every live hull that keeps a civilization flies the side it acts on.
fn read_the_sides(world: &mut World) {
    let hulls: Vec<(CivilizationId, Allegiance)> = world
        .query_filtered::<(&TraderMarket, &Allegiance), (
            Without<OwnedStationMarker>,
            Without<PlayerFleetMarker>,
            Without<NeutralizedMarker>,
        )>()
        .iter(world)
        .map(|(market, side)| (market.civilization, *side))
        .collect();
    for (civilization, side) in hulls {
        let wanted = kit::relation_of(world, civilization).side();
        let mut war = world.resource_mut::<War>();
        war.sides_read += 1;
        if side != wanted {
            war.faults.push(format!(
                "a hull of {} flies {side:?}, not {wanted:?}",
                civilization.name()
            ));
        }
    }
}

/// Make `hull` a ship of `civilization`, once it is built.
fn enlist(world: &mut World, hull: Entity, civilization: CivilizationId) -> bool {
    if world.get::<ShipInventory>(hull).is_none() || world.get::<HullRadius>(hull).is_none() {
        return false;
    }
    world.entity_mut(hull).insert(TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization,
        role_preference: [0.0, 0.0, 0.0, 1.0],
        target: BTreeMap::new(),
    });
    true
}

/// Take the staged hulls away.
fn clear_the_stage(world: &mut World) {
    for hull in kit::hulls_named(world, "staged_") {
        world.despawn(hull);
    }
    kit::trim_the_wrecks(world, 0);
}

/// A raid in four steps: three hulls set out, enlisted, taken out by the
/// player's hand, and the table read against what the edges say.
fn raid_step(world: &mut World, n: u32) {
    let Some(mut raid) = world.resource_mut::<War>().raid.take() else {
        begin_a_raid(world, n);
        return;
    };
    raid.age += 1;
    let hulls = kit::hulls_named(world, "staged_");
    match raid.age {
        1 => {}
        2 => {
            for hull in &hulls {
                if !enlist(world, *hull, raid.civilization) {
                    world
                        .resource_mut::<War>()
                        .faults
                        .push("a hull was not built in a second".into());
                }
            }
            raid.steps = world.resource::<War>().changes;
        }
        3 => {
            let Some(player) = the_player(world) else {
                return;
            };
            for hull in hulls {
                take_out(world, player, hull);
            }
        }
        4 => {}
        _ => {
            judge_the_raid(world, &raid);
            clear_the_stage(world);
            return;
        }
    }
    world.resource_mut::<War>().raid = Some(raid);
}

fn begin_a_raid(world: &mut World, n: u32) {
    let Some(at) = kit::player_at(world) else {
        return;
    };
    let living = &world.resource::<Neighbourhood>().living;
    let Some(civilization) = living.get(n as usize % living.len().max(1)).copied() else {
        return;
    };
    // An enemy steps no further down, so the raid starts above that.
    let start = if kit::dice(n, 2) < 0.5 {
        RelationType::Ally
    } else {
        RelationType::Neutral
    };
    world.trigger(SetRelationRequest {
        civilization,
        relation: start,
    });
    world.flush();
    let field = CivilizationField::new(DRILL_SEED);
    let before = field
        .neighbours(civilization.node)
        .into_iter()
        .map(|other| other.id)
        .chain([civilization])
        .map(|other| (other, table(world, other)))
        .collect();
    for i in 0..TAKEN {
        let number = kit::next_number(world);
        let off = Vec3::new(400.0 * (i as f32 - 1.0), 0.0, -1_800.0);
        let hull = kit::drifter(&format!("staged_{number}"), PICKET, Meters3(at.get() + off));
        kit::spawn(world, &hull);
    }
    world.resource_mut::<War>().raid = Some(Raid {
        civilization,
        before,
        steps: 0,
        age: 0,
    });
}

/// Spend every gun of `hull`, as the player's own fire would.
fn take_out(world: &mut World, player: Entity, hull: Entity) {
    let mut guns = kit::parts_of::<TurretSectionMarker>(world, hull);
    guns.extend(kit::parts_of::<TorpedoSectionMarker>(world, hull));
    guns.extend(kit::parts_of::<RailgunSectionMarker>(world, hull));
    for gun in guns {
        let left = world
            .get::<Health>(gun)
            .map_or(0.0, |health| health.current);
        if left > 0.0 {
            world.trigger(HealthApplyDamage {
                entity: gun,
                source: Some(player),
                amount: left,
            });
            world.flush();
        }
    }
}

fn judge_the_raid(world: &mut World, raid: &Raid) {
    let field = CivilizationField::new(DRILL_SEED);
    let mut due = 0;
    let mut faults = Vec::new();
    for (civilization, before) in &raid.before {
        let wanted = if *civilization == raid.civilization {
            before.stepped(-1)
        } else {
            match field.edge(raid.civilization.node, civilization.node) {
                Some(RelationType::Ally) => before.stepped(-1),
                Some(RelationType::Enemy) => before.stepped(1),
                _ => *before,
            }
        };
        due += u32::from(wanted != *before);
        let after = table(world, *civilization);
        if after != wanted {
            faults.push(format!(
                "raid on {}: {} went {before:?} to {after:?}, not {wanted:?}",
                raid.civilization.name(),
                civilization.name()
            ));
        }
    }
    let mut war = world.resource_mut::<War>();
    let told = war.changes - raid.steps;
    if told != due {
        faults.push(format!(
            "raid on {}: {told} steps told of, {due} made",
            raid.civilization.name()
        ));
    }
    war.raids += 1;
    war.spread += due.saturating_sub(1);
    war.faults.extend(faults);
}

/// Three steps for each war: a purse too thin, a purse that pays, a reading.
fn buy_peace(world: &mut World, n: u32) {
    let living = world.resource::<Neighbourhood>().living.clone();
    let Some(civilization) = living.get(n as usize / 3 % living.len().max(1)).copied() else {
        return;
    };
    let price = ceasefire_cr(&civilization) as u32;
    match n % 3 {
        0 => {
            world.trigger(SetRelationRequest {
                civilization,
                relation: RelationType::Enemy,
            });
            world.flush();
            kit::set_credits(world, price - 1);
            world.write_message(CeasefireCommand { civilization });
        }
        1 => {
            let held = (table(world, civilization), kit::purse(world));
            let mut war = world.resource_mut::<War>();
            if held == (RelationType::Enemy, price - 1) {
                war.poor += 1;
            } else {
                war.faults.push(format!(
                    "{} with {} cr of {price}: {held:?}",
                    civilization.name(),
                    price - 1
                ));
            }
            kit::set_credits(world, PURSE);
            world.write_message(CeasefireCommand { civilization });
        }
        _ => {
            let held = (table(world, civilization), kit::purse(world));
            let mut war = world.resource_mut::<War>();
            if held == (RelationType::Neutral, PURSE - price) {
                war.peace += 1;
                war.paid += u64::from(price);
            } else {
                war.faults.push(format!(
                    "peace with {} for {price} cr left {held:?}",
                    civilization.name()
                ));
            }
        }
    }
}

/// Four kinds of bout in turn: a hostile pair of neutrals, a calm pair, a
/// pair on the player's enemy side, and a hostile pair of the player's friends.
fn open_a_bout(world: &mut World, n: u32) {
    let Some(at) = kit::player_at(world) else {
        return;
    };
    let near = world.resource::<Neighbourhood>();
    let turn = n as usize / 4;
    let pick = |pairs: &[[CivilizationId; 2]]| pairs.get(turn % pairs.len().max(1)).copied();
    let (pair, relation, each_other, the_player) = match n % 4 {
        0 => (pick(&near.enemies), RelationType::Neutral, true, false),
        1 => (pick(&near.calm), RelationType::Neutral, false, false),
        2 => (pick(&near.calm), RelationType::Enemy, false, true),
        _ => (pick(&near.enemies), RelationType::Ally, true, false),
    };
    let Some(pair) = pair else {
        return;
    };
    for civilization in pair {
        kit::set_relation(world, civilization, relation);
    }
    let ids = [0.5, -0.5].map(|side: f32| {
        let number = kit::next_number(world);
        let id = format!("staged_{number}");
        let off = Vec3::new(GAP.get() * side, 0.0, -1_200.0);
        // The pickets face each other, or the player they are after.
        let nose = if the_player { -off } else { Vec3::X * -side };
        let ship = kit::turned(
            kit::ai_ship(&id, PICKET, Allegiance::Neutral, Meters3(at.get() + off)),
            Transform::default().looking_to(nose, Vec3::Y).rotation,
        );
        kit::spawn(world, &ship);
        id
    });
    world.resource_mut::<War>().bout = Some(Bout {
        ids,
        civilizations: pair,
        each_other,
        the_player,
        landed: false,
        hits: 0,
        hits_on_player: 0,
        aims: BTreeSet::new(),
    });
}

/// Read who each picket is after and who hit whom since the last frame.
fn watch_the_bout(world: &mut World) {
    let Some(mut bout) = world.resource_mut::<War>().bout.take() else {
        return;
    };
    let hulls = bout.ids.clone().map(|id| kit::hull_named(world, &id));
    let player = the_player(world);
    if let Some(player) = player {
        kit::heal(world, player);
    }
    if !bout.landed {
        if let [Some(a), Some(b)] = hulls {
            bout.landed =
                enlist(world, a, bout.civilizations[0]) && enlist(world, b, bout.civilizations[1]);
        }
        world.resource_mut::<War>().bout = Some(bout);
        return;
    }
    let clock = world.resource::<Time<Virtual>>();
    let since = clock.elapsed_secs_f64() - clock.delta_secs_f64();
    let hit_by = |body: Entity| {
        world
            .get::<LastAttacker>(body)
            .filter(|last| last.at > since)
            .map(|last| last.attacker)
    };
    for (at, hull) in hulls.iter().enumerate() {
        let (Some(hull), Some(other)) = (*hull, hulls[1 - at]) else {
            continue;
        };
        if world.get::<AITarget>(hull).and_then(|target| target.0) == Some(other) {
            bout.aims.insert(at);
        }
        bout.hits += u32::from(hit_by(hull) == Some(other));
        bout.hits_on_player += u32::from(player.is_some_and(|player| hit_by(player) == Some(hull)));
    }
    world.resource_mut::<War>().bout = Some(bout);
}

fn close_the_bout(world: &mut World) {
    let Some(bout) = world.resource_mut::<War>().bout.take() else {
        return;
    };
    clear_the_stage(world);
    let names = bout.civilizations.map(|civilization| civilization.name());
    let read = format!(
        "{} and {}: {} aim at the other, {} hits, {} on the player",
        names[0],
        names[1],
        bout.aims.len(),
        bout.hits,
        bout.hits_on_player
    );
    mark(world, read.clone());
    let mut war = world.resource_mut::<War>();
    if !bout.landed {
        war.faults.push(format!("{read}: never enlisted"));
        return;
    }
    if bout.each_other {
        war.fights.0 += 1;
        war.fights.1 += u32::from(!bout.aims.is_empty() && bout.hits > 0);
        war.fights.2 += bout.hits;
    } else {
        war.calm.0 += 1;
        war.calm.1 += u32::from(!bout.aims.is_empty() || bout.hits > 0);
    }
    if bout.the_player {
        war.hunts.0 += 1;
        war.hunts.1 += u32::from(bout.hits_on_player > 0);
    } else if !bout.each_other && bout.hits_on_player > 0 {
        // A stray of a fight can reach the player, a calm pair fires none.
        war.faults.push(format!("{read}: not an enemy"));
    }
}
