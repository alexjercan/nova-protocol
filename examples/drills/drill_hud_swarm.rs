//! drill_hud_swarm: signs for hundreds of bodies, each on its own body.
//!
//! 120 hulls and 160 beacons are set round a ship at rest, and half of the
//! beacons and some of the hulls get an objective marker. Sides change, hulls
//! lose their computers, markers are moved and renamed, and the view turns.
//! Four times a second the drill holds every sign against its body: one sign
//! each, the right color, the right words, on the screen when the body is.
//! In the end every body goes and must take its sign with it.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::{prelude::*, ui::UiGlobalTransform, window::PrimaryWindow};
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_authoring::scenario_helpers::prelude::*;
use nova_protocol::prelude::*;

const HULLS: u32 = 120;
const BEACONS: u32 = 160;
/// Hulls that carry an objective marker too.
const MARKED_HULLS: u32 = 20;
const HULL_DESIGNS: [&str; 3] = ["base/raider", "base/patrol_picket", "base/training_picket"];
const SIDES: [Allegiance; 3] = [Allegiance::Player, Allegiance::Enemy, Allegiance::Neutral];

/// Looks in a row that must find the same fault. A sign may trail its body by
/// a frame or two; one that is wrong for a second is wrong.
const PATIENCE: u32 = 4;
/// A body this near the edge of the view (logical px) may be in or out.
const EDGE: f32 = 80.0;

#[derive(Resource, Default)]
struct Audit {
    looks: u32,
    /// What is wrong now, and for how many looks in a row.
    strikes: BTreeMap<String, u32>,
    faults: BTreeSet<String>,
    most: [usize; 3],
    colors: [usize; 3],
    chevrons: usize,
    in_view: usize,
    out_of_view: usize,
}

#[derive(Resource, Default)]
struct Done {
    flips: u32,
    crippled: u32,
    attached: u32,
    renamed: u32,
    detached: u32,
}

fn main() -> AppExit {
    Drill::new("drill_hud_swarm", Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Audit>();
            app.init_resource::<Done>();
        })
        .act("alone", 15.0, kit::watch_the_nodes)
        .act("the bodies arrive", 80.0, |world, beat| {
            arrive(world, beat);
            turn_the_view(world, beat);
            audit(world, beat);
        })
        .check("every body has one sign", |world| {
            let audit = world.resource::<Audit>();
            let [hulls, beacons, marked] = audit.most;
            clean(
                world,
                hulls >= HULLS as usize
                    && beacons >= BEACONS as usize
                    && marked >= (BEACONS / 2 + MARKED_HULLS) as usize,
                format!("{hulls} hulls, {beacons} beacons, {marked} marked"),
            )
        })
        .act("sides change", 80.0, |world, beat| {
            change_sides(world, beat);
            turn_the_view(world, beat);
            audit(world, beat);
        })
        .enter(|world| world.insert_resource(Audit::default()))
        .check("signs follow their hulls", |world| {
            let audit = world.resource::<Audit>();
            let done = world.resource::<Done>();
            clean(
                world,
                done.flips >= 250
                    && done.crippled >= 20
                    && audit.chevrons >= 15
                    && audit.colors.iter().all(|count| *count >= 20),
                format!(
                    "{} flips, {} hulls crippled, most of each color {:?}, most chevrons {}",
                    done.flips, done.crippled, audit.colors, audit.chevrons
                ),
            )
        })
        .act("markers move", 90.0, |world, beat| {
            move_markers(world, beat);
            turn_the_view(world, beat);
            audit(world, beat);
        })
        .enter(|world| world.insert_resource(Audit::default()))
        .check("markers follow their orders", |world| {
            let done = world.resource::<Done>();
            clean(
                world,
                done.detached >= 80 && done.renamed >= 80 && done.attached >= 180,
                format!(
                    "{} attached, {} renamed, {} detached",
                    done.attached, done.renamed, done.detached
                ),
            )
        })
        .check("signs show when their hulls do", |world| {
            let audit = world.resource::<Audit>();
            clean(
                world,
                audit.in_view >= 1_000 && audit.out_of_view >= 1_000,
                format!(
                    "{} looks at a hull in view, {} at one out of it",
                    audit.in_view, audit.out_of_view
                ),
            )
        })
        .act("the bodies leave", 40.0, |world, beat| {
            leave(world, beat);
            turn_the_view(world, beat);
            audit(world, beat);
        })
        .enter(|world| world.insert_resource(Audit::default()))
        .check("signs go with their bodies", |world| {
            let hulls =
                kit::count::<(With<SpaceshipRootMarker>, Without<PlayerSpaceshipMarker>)>(world);
            let beacons = kit::count::<With<BeaconMarker>>(world);
            let signs = [
                kit::count::<With<AllegianceMarkerHudMarker>>(world),
                kit::count::<With<BeaconChipHudMarker>>(world),
                kit::count::<With<ObjectiveMarkerChipHudMarker>>(world),
            ];
            clean(
                world,
                hulls == 0 && beacons == 0 && signs == [0; 3],
                format!("{hulls} hulls and {beacons} beacons left, signs left {signs:?}"),
            )
        })
        .act("alone again", 15.0, kit::watch_the_nodes)
        .check("the nodes came back", kit::the_nodes_came_back)
        .check("one player flies", kit::one_player_flies)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    kit::void_scene(
        world,
        "drill_swarm",
        vec![kit::player_ship("me", "base/interceptor", Meters3::ZERO)],
    )
}

fn hull_id(n: u32) -> String {
    format!("hull_{n}")
}

fn beacon_id(n: u32) -> String {
    format!("mark_{n}")
}

/// Claim `ok` with the number of looks, and no sign that stayed wrong.
fn clean(world: &World, ok: bool, read: String) -> Result<String, String> {
    let audit = world.resource::<Audit>();
    let shown: Vec<&String> = audit.faults.iter().take(8).collect();
    kit::claim(
        ok && audit.faults.is_empty() && audit.looks >= 60,
        format!(
            "{read}; {} looks, {} signs wrong: {shown:?}",
            audit.looks,
            audit.faults.len()
        ),
    )
}

/// Two hulls and three beacons at a time, until all are there.
fn arrive(world: &mut World, beat: Beat) {
    if !beat.every(0.8) {
        return;
    }
    let step = beat.count(0.8);
    for n in (step * 2..step * 2 + 2).filter(|n| *n < HULLS) {
        let at = kit::shell_point(n, HULLS, Meters(3_000.0 + 3_000.0 * kit::dice(n, 1)));
        let design = HULL_DESIGNS[n as usize % HULL_DESIGNS.len()];
        let side = SIDES[n as usize % SIDES.len()];
        let hull = kit::ship(
            &hull_id(n),
            design,
            Some(side),
            SpaceshipController::None,
            at,
        );
        kit::spawn(world, &hull);
        if n < MARKED_HULLS {
            attach(world, &hull_id(n), 0);
        }
    }
    for n in (step * 3..step * 3 + 3).filter(|n| *n < BEACONS) {
        let at = kit::shell_point(n, BEACONS, Meters(7_000.0 + 2_000.0 * kit::dice(n, 2)));
        kit::spawn(world, &kit::beacon(&beacon_id(n), at));
        if n % 2 == 0 {
            attach(world, &beacon_id(n), 0);
        }
    }
}

fn attach(world: &mut World, id: &str, name: u32) {
    let label = format!("GOAL {name}");
    kit::act_out(world, &attach_objective_marker(id, label));
    world.resource_mut::<Done>().attached += 1;
}

/// Face a new way every few seconds, so each sign is seen in view and out.
fn turn_the_view(world: &mut World, beat: Beat) {
    if !beat.every(4.0) {
        return;
    }
    let toward = kit::dice_direction(beat.count(4.0) + 5);
    let up = if toward.y.abs() > 0.95 {
        Vec3::X
    } else {
        Vec3::Y
    };
    if let Some(player) = the_player(world) {
        let turn = Transform::default().looking_to(toward, up).rotation;
        kit::place(world, player, Meters3::ZERO, turn, MetersPerSecond3::ZERO);
    }
    nova_protocol::nova_debug::harness::aim_screen_centre_at(world, toward * 1_000.0);
}

/// Four hulls change side, and now and then one loses its computers.
fn change_sides(world: &mut World, beat: Beat) {
    if beat.every(1.0) {
        for lane in 0..4 {
            let n = beat.count(1.0) * 4 + lane;
            let side = SIDES[(kit::dice(n, 3) * 2.99) as usize];
            kit::act_out(
                world,
                &EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
                    id: hull_id(n % HULLS),
                    allegiance: side,
                }),
            );
            world.resource_mut::<Done>().flips += 1;
        }
    }
    if beat.every(3.0) {
        let id = hull_id(HULLS - 1 - beat.count(3.0) % HULLS);
        let Some(hull) = kit::hull_named(world, &id) else {
            mark(world, format!("{id} is gone"));
            return;
        };
        for computer in kit::parts_of::<ControllerSectionMarker>(world, hull) {
            kit::kill(world, computer);
        }
        world.resource_mut::<Done>().crippled += 1;
    }
}

/// One marker off, one renamed and one put on a bare beacon, in turn.
fn move_markers(world: &mut World, beat: Beat) {
    if !beat.every(1.0) {
        return;
    }
    let step = beat.count(1.0);
    let ids = marked_ids(world);
    let bare: Vec<String> = (0..BEACONS)
        .map(beacon_id)
        .filter(|id| !ids.contains(id))
        .collect();
    if let Some(id) = kit::pick(&ids, step, 4).cloned() {
        kit::act_out(world, &detach_objective_marker(id.as_str()));
        world.resource_mut::<Done>().detached += 1;
        let other = kit::pick(&ids, step, 5).filter(|other| **other != id);
        if let Some(other) = other.cloned() {
            attach(world, &other, step);
            world.resource_mut::<Done>().renamed += 1;
        }
    }
    if let Some(id) = kit::pick(&bare, step, 6).cloned() {
        attach(world, &id, step);
    }
}

fn marked_ids(world: &mut World) -> Vec<String> {
    let mut ids: Vec<String> = world
        .query_filtered::<&EntityId, With<ObjectiveMarkerTarget>>()
        .iter(world)
        .map(|id| id.0.clone())
        .collect();
    ids.sort();
    ids
}

/// Ten bodies at a time, marked ones and bare ones alike.
fn leave(world: &mut World, beat: Beat) {
    if !beat.every(1.0) {
        return;
    }
    let mut ids: Vec<String> = world
        .query_filtered::<&EntityId, (
            Or<(With<BeaconMarker>, With<SpaceshipRootMarker>)>,
            Without<PlayerSpaceshipMarker>,
        )>()
        .iter(world)
        .map(|id| id.0.clone())
        .collect();
    ids.sort();
    for id in ids.into_iter().take(10) {
        kit::act_out(world, &despawn_object(id));
    }
}

/// How many layers of the family `M` each body has.
fn signs_of<M: Component>(world: &mut World) -> BTreeMap<Entity, u32> {
    let mut signs = BTreeMap::new();
    for target in world
        .query_filtered::<&AnchoredChipTarget, With<M>>()
        .iter(world)
    {
        *signs.entry(target.0).or_default() += 1;
    }
    signs
}

/// Hold every sign against its body, and note what stays wrong.
fn audit(world: &mut World, beat: Beat) {
    if !beat.every(0.25) {
        return;
    }
    let mut wrong = BTreeSet::new();
    let hulls = audit_hulls(world, &mut wrong);
    let (beacons, marked) = audit_chips(world, &mut wrong);
    audit_the_edges(world, &mut wrong);

    let mut audit = world.resource_mut::<Audit>();
    audit.looks += 1;
    for (most, now) in audit.most.iter_mut().zip([hulls, beacons, marked]) {
        *most = (*most).max(now);
    }
    audit.strikes.retain(|fault, _| wrong.contains(fault));
    let mut stuck = Vec::new();
    for fault in wrong {
        let strikes = audit.strikes.entry(fault.clone()).or_default();
        *strikes += 1;
        if *strikes >= PATIENCE {
            stuck.push(fault);
        }
    }
    audit.faults.extend(stuck);
}

/// One triangle per hull that is not the player's, in the color of its side,
/// a chevron in its place on a hull that is out of the fight, and drawn when
/// the hull is in view.
fn audit_hulls(world: &mut World, wrong: &mut BTreeSet<String>) -> usize {
    let mut layers: BTreeMap<Entity, u32> = BTreeMap::new();
    for target in world
        .query_filtered::<&AllegianceMarkerTargetEntity, With<AllegianceMarkerHudMarker>>()
        .iter(world)
    {
        *layers.entry(target.0).or_default() += 1;
    }
    let triangles: BTreeMap<Entity, (Color, bool, bool)> = world
        .query_filtered::<(
            &AllegianceMarkerTargetEntity,
            &BorderColor,
            &Visibility,
            &ChildOf,
        ), With<AllegianceMarkerTriangleMarker>>()
        .iter(world)
        .map(|(target, border, seen, parent)| {
            let drawn = world
                .get::<Visibility>(parent.parent())
                .is_some_and(|sign| *sign != Visibility::Hidden);
            (target.0, (border.top, *seen == Visibility::Hidden, drawn))
        })
        .collect();
    let view = world
        .query_filtered::<(&Camera, &GlobalTransform), With<ScreenIndicatorCamera>>()
        .iter(world)
        .next()
        .map(|(camera, at)| (camera.clone(), *at));
    let hulls: Vec<(Entity, String, Allegiance, bool, Vec3)> = world
        .query_filtered::<(
            Entity,
            &EntityId,
            &Allegiance,
            Has<NeutralizedMarker>,
            &GlobalTransform,
        ), (With<SpaceshipRootMarker>, Without<PlayerSpaceshipMarker>)>()
        .iter(world)
        .map(|(hull, id, side, out, at)| (hull, id.0.clone(), *side, out, at.translation()))
        .collect();

    let mut colors = [0; 3];
    let (mut chevrons, mut within, mut without) = (0, 0, 0);
    for (hull, id, side, out, at) in &hulls {
        let count = layers.remove(hull).unwrap_or(0);
        if count != 1 {
            wrong.insert(format!("{id} has {count} triangles"));
        }
        let Some((color, hidden, drawn)) = triangles.get(hull) else {
            continue;
        };
        if *color != allegiance_color(Some(side)) {
            wrong.insert(format!("{id} is {side:?} in the wrong color"));
        }
        if hidden != out {
            wrong.insert(format!("{id} neutralized {out}, chevron {hidden}"));
        }
        if let Some(n) = SIDES.iter().position(|one| one == side) {
            colors[n] += 1;
        }
        chevrons += usize::from(*hidden);
        match view.as_ref().and_then(|view| in_view(view, *at)) {
            Some(true) => {
                within += 1;
                if !drawn {
                    wrong.insert(format!("{id} is in view without a sign"));
                }
            }
            Some(false) => {
                without += 1;
                if *drawn {
                    wrong.insert(format!("{id} is out of view with a sign"));
                }
            }
            None => {}
        }
    }
    if !layers.is_empty() {
        wrong.insert(format!("triangles on no hull: {:?}", layers.keys()));
    }
    let mut audit = world.resource_mut::<Audit>();
    for (most, now) in audit.colors.iter_mut().zip(colors) {
        *most = (*most).max(now);
    }
    audit.chevrons = audit.chevrons.max(chevrons);
    audit.in_view += within;
    audit.out_of_view += without;
    hulls.len()
}

/// Whether `at` is in the view, or `None` when it is too near the edge to say.
fn in_view((camera, eye): &(Camera, GlobalTransform), at: Vec3) -> Option<bool> {
    let size = camera.logical_viewport_size()?;
    let ahead = eye.affine().inverse().transform_point3(at).z < 0.0;
    let point = camera.world_to_viewport(eye, at).ok();
    let Some(point) = point.filter(|_| ahead) else {
        return Some(false);
    };
    let inner = Rect::from_corners(Vec2::splat(EDGE), size - EDGE);
    let outer = Rect::from_corners(Vec2::splat(-EDGE), size + EDGE);
    if inner.contains(point) {
        Some(true)
    } else if !outer.contains(point) {
        Some(false)
    } else {
        None
    }
}

/// One chip per beacon and per marked body. A marked beacon hands its own chip
/// over. Every chip reads the name and the range of its body.
fn audit_chips(world: &mut World, wrong: &mut BTreeSet<String>) -> (usize, usize) {
    let mut chips = signs_of::<BeaconChipHudMarker>(world);
    let mut marks = signs_of::<ObjectiveMarkerChipHudMarker>(world);
    let eye = the_player(world)
        .and_then(|player| world.get::<GlobalTransform>(player))
        .map(GlobalTransform::translation);
    let words = |label: &str, at: Vec3| {
        eye.map(|eye| {
            let range = Meters::from_engine(eye.distance(at));
            format!("{label}  {}", nova_ui::units::distance(range))
        })
    };
    // What each body's chips should read, by body and family.
    let mut told: BTreeMap<(Entity, bool), (String, Option<String>)> = BTreeMap::new();
    let mut handed_over = BTreeSet::new();
    let (mut beacons, mut marked) = (0, 0);
    for (body, id, label, target, at) in world
        .query::<(
            Entity,
            &EntityId,
            Option<&BeaconLabel>,
            Option<&ObjectiveMarkerTarget>,
            &GlobalTransform,
        )>()
        .iter(world)
    {
        let at = at.translation();
        if let Some(label) = label {
            beacons += 1;
            let count = chips.remove(&body).unwrap_or(0);
            if count != 1 {
                wrong.insert(format!("{} has {count} beacon chips", id.0));
            }
            told.insert((body, false), (id.0.clone(), words(&label.0, at)));
        }
        if let Some(target) = target {
            marked += 1;
            let count = marks.remove(&body).unwrap_or(0);
            if count != 1 {
                wrong.insert(format!("{} has {count} markers", id.0));
            }
            told.insert((body, true), (id.0.clone(), words(&target.label, at)));
            handed_over.insert(body);
        }
    }
    if !chips.is_empty() || !marks.is_empty() {
        wrong.insert(format!(
            "chips on no body: {} beacon, {} marker",
            chips.len(),
            marks.len()
        ));
    }

    // The anchor of a beacon's own chip.
    for (anchor, parent) in world
        .query_filtered::<(&ScreenIndicatorAnchor, &ChildOf), With<AnchoredChipNodeMarker>>()
        .iter(world)
    {
        let layer = parent.parent();
        if world.get::<BeaconChipHudMarker>(layer).is_none() {
            continue;
        }
        let Some(body) = world.get::<AnchoredChipTarget>(layer) else {
            continue;
        };
        if anchor.0.is_none() != handed_over.contains(&body.0) {
            let id = told.get(&(body.0, false)).map(|(id, _)| id.as_str());
            wrong.insert(format!(
                "{id:?} marked {}, own chip on {}",
                handed_over.contains(&body.0),
                anchor.0.is_some()
            ));
        }
    }
    for (text, parent) in world
        .query_filtered::<(&Text, &ChildOf), With<AnchoredChipLabelMarker>>()
        .iter(world)
    {
        let Some(layer) = world.get::<ChildOf>(parent.parent()).map(ChildOf::parent) else {
            continue;
        };
        let mark = world.get::<ObjectiveMarkerChipHudMarker>(layer).is_some();
        let Some(body) = world.get::<AnchoredChipTarget>(layer) else {
            continue;
        };
        if let Some((id, Some(words))) = told.get(&(body.0, mark)) {
            if text.0 != *words {
                wrong.insert(format!("{id} reads '{}', not '{words}'", text.0));
            }
        }
    }
    (beacons, marked)
}

/// A chip that is drawn has its middle on the screen.
fn audit_the_edges(world: &mut World, wrong: &mut BTreeSet<String>) {
    let Some(size) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .map(|window| window.physical_size().as_vec2())
    else {
        return;
    };
    let screen = Rect::from_corners(Vec2::ZERO, size);
    for (node, place, seen, name) in world
        .query_filtered::<(
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Name,
        ), With<AnchoredChipNodeMarker>>()
        .iter(world)
    {
        if seen.get() && node.size().min_element() > 0.0 && !screen.contains(place.translation) {
            wrong.insert(format!("a {name} is drawn off the screen"));
        }
    }
}
