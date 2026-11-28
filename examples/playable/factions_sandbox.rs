//! factions_sandbox: the Factions tab by hand, its table of met
//! civilizations, the picked civilization's detail and the Ceasefire with an
//! Enemy, docked at SHOP and away from it.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's chart and stances
//! on top, landed once the player docks at SHOP and HOME is the player's.
//! [`cast`] picks, from the seeds alone, a keeper K at node `[0, 0, 0]` of a
//! seed with two living neighbours the seed reads Neutral, W and P, and a
//! seeded Enemy B that is not K's neighbour:
//!
//! - SHOP's market is K's, as the generator writes a station of K's;
//! - the chart holds SHOP (`STN-1`, seen docked, so it reads its name), HOME
//!   (`STN-2`, owned), and two stations the sensors found with no body in
//!   the void: [`YARD_ID`] (`STN-3`) of B and [`WAR_YARD_ID`] (`STN-4`) of W.
//!   W's station keeps it met after its Ceasefire, when its stance record
//!   says nothing the seed does not and is dropped;
//! - the stance table holds one offence against K, W made Enemy
//!   [`WAR_AGE`] seconds ago (it clears on the decay), and P provoked
//!   [`PROVOKED_AGE`] seconds ago (Hostile, no Ceasefire). B is Enemy by its
//!   seed (it never clears) and no charted station takes its Ceasefire;
//! - [`ChartSectorEdge`] is [`SECTOR_EDGE`], as a streamed world sets it.
//!
//! What to try:
//!
//! 1. `Tab`, then the Factions tab: K, W, P and B, each with its Standing,
//!    Clears, Offences, Merits, Stations, Adv and, for W and B, the
//!    Ceasefire price. The Standing filter narrows the rows;
//! 2. pick W: Neighbours lists K with its standing and the neighbours you
//!    never met muted. Ceasefire names SHOP with `here`, and the button is
//!    live: press it, W turns Neutral and its price moves to SHOP;
//! 3. pick B: Ceasefire reads `-` at At, the button is disabled and Open in
//!    Ceasefire at is muted;
//! 4. undock and open Factions again: W's Ceasefire is disabled, and Map in
//!    Open in shows SHOP on the Map's Sectors view.
//!
//! ```text
//! nix develop --command cargo run --example factions_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk undocks and reads W's Ceasefire disabled with no `here`, follows its
//! Map link to SHOP on the Map, reads SHOP's Standing and Faction row with no
//! diplomacy verb, follows Faction back to K, docks again, reads W's
//! Ceasefire short (price red, disabled, `here`) and then ready, presses it
//! and reads W Neutral, the player's balance down by the price and SHOP's up
//! by it. With `NOVA_CAPTURE=1` it shoots `factions-undocked`,
//! `map-nofines`, `factions-docked-short`, `factions-docked` and
//! `factions-ceasefire`, each `-phosphor.png` and `-hardware.png`, then
//! exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, Staging, HOME_ID, SHOP_ID};

#[derive(Parser)]
#[command(name = "factions_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Factions tab by hand: met civilizations, the detail and the Ceasefire",
    long_about = None
)]
struct Cli;

/// The cell edge the chart reads, as a streamed world's config sets it.
const SECTOR_EDGE: Meters = Meters(32_000.0);
/// The chart-only station of B, the seeded Enemy no charted station takes
/// the Ceasefire with.
const YARD_ID: &str = "enemy_yard";
/// The chart-only station of W, the Enemy SHOP takes the Ceasefire with.
const WAR_YARD_ID: &str = "war_yard";
/// Play seconds since W was made Enemy, so its Clears reads the decay left.
const WAR_AGE: f64 = 1_800.0;
/// Play seconds since P was provoked, so it reads Hostile with time left.
const PROVOKED_AGE: f64 = 140.0;
/// What the player holds over W's price once docked and ready.
const SPARE_CR: u32 = 8_250;

/// The civilizations the example stages, picked from the seeds alone.
#[derive(Clone, Copy, Debug)]
struct Cast {
    /// SHOP's keeper.
    keeper: CivilizationId,
    /// A Neutral neighbour of the keeper's, made Enemy: the Ceasefire SHOP
    /// takes.
    war: CivilizationId,
    /// A Neutral neighbour of the keeper's, provoked: Hostile.
    provoked: CivilizationId,
    /// A seeded Enemy no neighbour of the keeper's.
    seeded_enemy: CivilizationId,
}

/// The first seed whose node `[0, 0, 0]` holds a living keeper the seed does
/// not read Enemy, with two living neighbours it reads Neutral, and a seeded
/// Enemy on the same seed that is not the keeper's neighbour.
fn cast() -> Cast {
    (0..256u32)
        .find_map(|seed| {
            let field = CivilizationField::new(seed);
            let keeper = field.civilization([0, 0, 0]);
            if keeper.status != CivilizationStatusType::Living || keeper.stance == StanceType::Enemy
            {
                return None;
            }
            let neighbours = field.neighbours([0, 0, 0]);
            let neutrals: Vec<CivilizationId> = neighbours
                .iter()
                .filter(|neighbour| neighbour.stance == StanceType::Neutral)
                .map(|neighbour| neighbour.id)
                .collect();
            if neutrals.len() < 2 {
                return None;
            }
            let seeded_enemy = (1..64).find_map(|x| {
                let id = CivilizationId {
                    world_seed: seed,
                    node: [x, 0, 0],
                };
                (seeded_stance(&id) == StanceType::Enemy
                    && neighbours.iter().all(|neighbour| neighbour.id != id))
                .then_some(id)
            })?;
            Some(Cast {
                keeper: keeper.id,
                war: neutrals[0],
                provoked: neutrals[1],
                seeded_enemy,
            })
        })
        .expect("factions_sandbox: a seed in [0, 256) holds the cast")
}

/// W's Ceasefire price.
fn war_price() -> u32 {
    u32::try_from(ceasefire_cr(&cast().war)).expect("factions_sandbox: a price fits a balance")
}

/// Whether the chart and stance fixture landed.
#[derive(Resource, Default, Debug)]
struct FactionsStaging {
    landed: bool,
}

/// The last `Ceasefire` credit change seen on SHOP and on the player, as
/// `(previous, current)`.
#[derive(Resource, Default, Debug)]
struct CeasefireSeen {
    shop: Option<(u32, u32)>,
    player: Option<(u32, u32)>,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    app.init_resource::<FactionsStaging>();
    app.init_resource::<CeasefireSeen>();
    app.add_systems(
        Update,
        (
            stage_the_factions.run_if(in_state(GameStates::Playing)),
            // The reports drain on the next fixed tick, so they are read
            // here, after the Ceasefire wrote them.
            see_the_ceasefire.after(nova_protocol::nova_interface::factions::FactionsPaneSystems),
        ),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Factions: pick the Enemy, Ceasefire. Undock to see it disabled.",
            ),
        );
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// Once the player is docked at SHOP and HOME is the player's: give SHOP the
/// keeper's market, chart the three stations and the origin, and write the
/// stance table.
fn stage_the_factions(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.docked || !staging.owned || world.resource::<FactionsStaging>().landed {
        return;
    }
    let Some(shop) = station_void::station_root(world, SHOP_ID) else {
        return;
    };
    world.resource_mut::<FactionsStaging>().landed = true;
    let cast = cast();
    world
        .get_mut::<TraderMarket>(shop)
        .expect("factions_sandbox: SHOP keeps a market")
        .civilization = cast.keeper;
    let now = world.resource::<WorldClock>().play_seconds;
    world.insert_resource(ChartSectorEdge(SECTOR_EDGE));
    if !world.contains_resource::<Chart>() {
        world.init_resource::<Chart>();
    }
    let mut chart = world.resource_mut::<Chart>();
    chart.visit(SectorCoord::ORIGIN, vec![ClusterType::AsteroidRich], now);
    for (id, name, owned, civilization) in [
        (SHOP_ID, "SHOP", false, Some(cast.keeper)),
        (HOME_ID, "HOME", true, None),
    ] {
        chart.record_station(
            &body_id(id),
            false,
            owned,
            civilization,
            StationSummary {
                name: name.to_string(),
                services: vec![StationServiceType::Jobs],
                stock: Vec::new(),
                stored: Vec::new(),
            },
            now,
        );
    }
    for (coord, stem, civilization) in [
        (SectorCoord::new(1, 0, 0), YARD_ID, cast.seeded_enemy),
        (SectorCoord::new(0, 0, -1), WAR_YARD_ID, cast.war),
    ] {
        chart.find_station(
            &GeneratedBodyId::new(coord, stem, 0),
            false,
            false,
            Some(civilization),
            now,
        );
    }
    let war_at = (now - WAR_AGE).max(0.0);
    let provoked_at = (now - PROVOKED_AGE).max(0.0);
    let mut stances = world.resource_mut::<CivilizationStances>();
    stances.set(
        cast.war,
        seeded_stance(&cast.war),
        StanceType::Enemy,
        war_at,
    );
    apply_offence(&mut stances, cast.keeper, now);
    stances.provoke(cast.provoked, seeded_stance(&cast.provoked), provoked_at);
    // The void runs no open world to meet the charted keepers.
    for civilization in [cast.keeper, cast.seeded_enemy, cast.war] {
        stances.meet(civilization);
    }
    info!(
        "factions_sandbox: the chart and stances are staged: keeper {}, war {} at {} cr, \
         provoked {}, seeded Enemy {}",
        cast.keeper.name(),
        cast.war.name(),
        war_price(),
        cast.provoked.name(),
        cast.seeded_enemy.name()
    );
}

/// Record each `Ceasefire` credit change on SHOP and the player.
fn see_the_ceasefire(
    q_ships: Query<(&EntityId, &ShipInventoryReports), With<SpaceshipRootMarker>>,
    mut seen: ResMut<CeasefireSeen>,
) {
    for (id, reports) in &q_ships {
        for report in &reports.0 {
            let ShipInventoryReport::CreditsChanged {
                previous_cr,
                current_cr,
                cause: CreditChangeCauseType::Ceasefire,
            } = report
            else {
                continue;
            };
            let change = Some((*previous_cr, *current_cr));
            if id.0 == SHOP_ID {
                seen.shop = change;
            } else if id.0 == station_void::PLAYER_ID {
                seen.player = change;
            }
        }
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            factions::{prelude::*, FactionsRuntime},
            map::prelude::MAP_OPEN_FACTIONS,
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::Short,
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// The Map detail panel's scrolled body.
    const MAP_PANEL_BODY: &str = "MapPanelBody";
    /// SHOP's chart code.
    const SHOP_CODE: &str = "STN-1";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The texts and spans under the node named `name`, in tree order.
    fn texts_under(world: &World, name: &str) -> Vec<String> {
        let Some(mut named) = world.try_query::<(Entity, &Name)>() else {
            return Vec::new();
        };
        let Some(root) = named
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
        else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                out.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                out.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The node named `name`.
    fn named(world: &World, name: &str) -> Option<Entity> {
        world.try_query::<(Entity, &Name)>().and_then(|mut names| {
            names
                .iter(world)
                .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
        })
    }

    /// The table stance of `civilization` now.
    fn table_of(world: &World, civilization: CivilizationId) -> StanceType {
        let now = world.resource::<WorldClock>().play_seconds;
        standing(world.resource::<CivilizationStances>(), &civilization, now).table
    }

    /// The Ceasefire section stands with every word of `words`, its button
    /// disabled exactly when `disabled` and its price red exactly when
    /// `short`.
    fn the_ceasefire_reads(words: Vec<String>, disabled: bool, short: bool) -> Arc<Predicate> {
        when(move |world| {
            let shown = texts_under(world, FACTIONS_CEASEFIRE);
            let button = named(world, FACTIONS_CEASEFIRE_BUTTON);
            let price = named(world, FACTIONS_CEASEFIRE_PRICE);
            words.iter().all(|word| shown.contains(word))
                && button.is_some_and(|button| {
                    world.get::<bevy::ui::InteractionDisabled>(button).is_some() == disabled
                })
                && price
                    .and_then(|price| world.get::<Short>(price))
                    .map(|on| on.0)
                    == Some(short)
        })
    }

    /// Assert the Ceasefire section as [`the_ceasefire_reads`] and that it
    /// shows `here` exactly when `here`.
    fn assert_the_ceasefire(world: &World, what: &str, disabled: bool, short: bool, here: bool) {
        let shown = texts_under(world, FACTIONS_CEASEFIRE_AT);
        assert_eq!(
            shown.iter().any(|text| text.eq_ignore_ascii_case("here")),
            here,
            "factions_sandbox: {what}: At shows here only docked at a taker: {shown:?}"
        );
        assert!(
            shown.iter().any(|text| text == "SHOP"),
            "factions_sandbox: {what}: At names SHOP: {shown:?}"
        );
        assert!(
            the_ceasefire_reads(Vec::new(), disabled, short)(world),
            "factions_sandbox: {what}: the button is disabled {disabled}, the price short \
             {short}: {:?}",
            texts_under(world, FACTIONS_CEASEFIRE)
        );
    }

    /// The interface shows `pane`.
    fn the_pane_is(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| world.get_resource::<InterfacePaneType>() == Some(&pane))
    }

    /// Open Factions with W picked.
    fn open_the_war(world: &mut World) {
        world.resource_mut::<FactionsRuntime>().show(cast().war);
        station_void::open_pane(world, InterfacePaneType::Factions);
    }

    /// Set the player's balance.
    fn hold(credits: u32) -> impl Fn(&mut World) {
        move |world: &mut World| {
            let player = station_void::player_root(world).expect("the player flies");
            world
                .get_mut::<ShipCredits>(player)
                .expect("the player has a balance")
                .0 = credits;
        }
    }

    fn theme(id: &'static str) -> impl Fn(&mut World) {
        move |world: &mut World| {
            world.resource_mut::<SelectedUiTheme>().0 = id.to_string();
        }
    }

    /// Shoot `<stem>-phosphor.png`, switch to Hardware, shoot
    /// `<stem>-hardware.png`, switch back.
    fn shoot_both(script: AutopilotPlugin<GameStates>, stem: &str) -> AutopilotPlugin<GameStates> {
        let phosphor = format!("{stem}-phosphor.png");
        let hardware = format!("{stem}-hardware.png");
        let (shot_p, shot_h) = (phosphor.clone(), hardware.clone());
        script
            .step(format!("factions sandbox: shoot {phosphor}"))
            .on_enter(move |world: &mut World| shoot(world, &shot_p))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("factions sandbox: switch to the Hardware theme")
            .on_enter(theme(HARDWARE_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("factions sandbox: shoot {hardware}"))
            .on_enter(move |world: &mut World| shoot(world, &shot_h))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("factions sandbox: switch back to the Phosphor theme")
            .on_enter(theme(PHOSPHOR_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// Whether the player is docked.
    fn docked() -> Arc<Predicate> {
        when(|world| {
            world
                .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
                .is_some_and(|mut docked| docked.iter(world).next().is_some())
        })
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new();
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            return script;
        }
        let cast = cast();
        let price = war_price();
        let price_text = cr_digits(u64::from(price));
        let script = script
            .step("factions sandbox: load the void, dock and stage the factions")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<FactionsStaging>()
                    .is_some_and(|staging| staging.landed)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("factions sandbox: undock")
            .on_enter(|world: &mut World| {
                let player = station_void::player_root(world).expect("the player flies");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(and(when(|world| !docked()(world)), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("factions sandbox: open Factions on the war, undocked")
            .on_enter(open_the_war)
            .until(and(
                the_ceasefire_reads(vec![price_text.clone()], true, false),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, FACTIONS_DETAIL)))
            .deadline(BEAT_SECS)
            .add()
            .step("factions sandbox: check the table and the war undocked")
            .on_enter(move |world: &mut World| {
                let table = texts_under(world, FACTIONS_TABLE);
                for civilization in [cast.keeper, cast.war, cast.provoked, cast.seeded_enemy] {
                    assert!(
                        table.contains(&civilization.name()),
                        "factions_sandbox: the table lists {}: {table:?}",
                        civilization.name()
                    );
                }
                assert!(
                    table
                        .iter()
                        .any(|text| text.eq_ignore_ascii_case("hostile")),
                    "factions_sandbox: the provoked Neutral reads Hostile: {table:?}"
                );
                assert!(
                    table.iter().any(|text| text == "Never"),
                    "factions_sandbox: the seeded Enemy never clears: {table:?}"
                );
                assert_the_ceasefire(world, "the war, undocked", true, false, false);
                info!(
                    "factions_sandbox: PASS undocked, the table lists the met civilizations and \
                     the war's Ceasefire names SHOP, disabled, with no here"
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_both(script, "factions-undocked")
            .click_named(
                "factions sandbox: follow Ceasefire at to the Map",
                FACTIONS_OPEN_MAP,
                and(
                    the_pane_is(InterfacePaneType::Map),
                    when(|world| {
                        let shown = texts_under(world, MAP_PANEL_BODY);
                        shown.iter().any(|text| text == SHOP_CODE)
                            && shown.iter().any(|text| text == "SHOP")
                    }),
                ),
                BEAT_SECS,
            )
            .step("factions sandbox: settle SHOP on the Map")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("factions sandbox: check the Map holds no diplomacy verb")
            .on_enter(|world: &mut World| {
                let shown = texts_under(world, MAP_PANEL_BODY);
                for word in ["Standing", "Faction"] {
                    assert!(
                        shown.iter().any(|text| text == word),
                        "factions_sandbox: SHOP's Map detail reads {word}: {shown:?}"
                    );
                }
                for verb in ["Ceasefire", "Pay fine", "Fines", "FINES"] {
                    assert!(
                        !shown.iter().any(|text| text == verb),
                        "factions_sandbox: the Map shows no {verb}: {shown:?}"
                    );
                }
                info!(
                    "factions_sandbox: PASS Map opens on SHOP: Standing and a Faction row, no \
                     diplomacy verb"
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_both(script, "map-nofines")
            .click_named(
                "factions sandbox: follow Faction back to the keeper",
                MAP_OPEN_FACTIONS,
                and(
                    the_pane_is(InterfacePaneType::Factions),
                    when(move |world| {
                        world.resource::<FactionsRuntime>().picked == Some(cast.keeper)
                    }),
                ),
                BEAT_SECS,
            )
            .step("factions sandbox: close the interface and dock at SHOP again")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .each(|world: &mut World, _, _| {
                station_void::berth_and_dock_at(world, SHOP_ID);
            })
            .until(and(docked(), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("factions sandbox: hold one short of the price and open the war")
            .on_enter(move |world: &mut World| {
                hold(price - 1)(world);
                open_the_war(world);
            })
            .until(and(
                the_ceasefire_reads(vec![price_text.clone()], true, true),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, FACTIONS_DETAIL)))
            .deadline(BEAT_SECS)
            .add()
            .step("factions sandbox: check the war docked and short")
            .on_enter(|world: &mut World| {
                assert_the_ceasefire(world, "the war, docked, short", true, true, true);
                info!(
                    "factions_sandbox: PASS docked one short, the price reads red, the button is \
                     disabled and At shows here"
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_both(script, "factions-docked-short")
            .step("factions sandbox: hold the price and some")
            .on_enter(hold(price + SPARE_CR))
            .until(and(
                the_ceasefire_reads(vec![price_text.clone()], false, false),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, FACTIONS_DETAIL)))
            .deadline(BEAT_SECS)
            .add()
            .step("factions sandbox: check the war docked and ready")
            .on_enter(|world: &mut World| {
                assert_the_ceasefire(world, "the war, docked, ready", false, false, true);
                info!("factions_sandbox: PASS docked with the price, the button is live");
            })
            .until(frames(1))
            .add();
        let script = shoot_both(script, "factions-docked");
        let shop_before = Arc::new(std::sync::Mutex::new(0u32));
        let (record, read) = (shop_before.clone(), shop_before);
        let script = script
            .step("factions sandbox: note SHOP's balance")
            .on_enter(move |world: &mut World| {
                *record.lock().unwrap() = ships_stations_void::credits_of(world, SHOP_ID);
            })
            .until(frames(1))
            .add()
            .click_named(
                "factions sandbox: press Ceasefire",
                FACTIONS_CEASEFIRE_BUTTON,
                when(move |world| table_of(world, cast.war) == StanceType::Neutral),
                BEAT_SECS,
            )
            .step("factions sandbox: settle the Ceasefire")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("factions sandbox: check the Ceasefire moved the price")
            .on_enter(move |world: &mut World| {
                let seen = world.resource::<CeasefireSeen>();
                assert_eq!(
                    seen.player,
                    Some((price + SPARE_CR, SPARE_CR)),
                    "factions_sandbox: the player pays the price once"
                );
                let before = *read.lock().unwrap();
                let shop = seen.shop.expect("factions_sandbox: SHOP takes the price");
                assert_eq!(
                    shop.1 - shop.0,
                    price,
                    "factions_sandbox: SHOP's balance rises by the price"
                );
                assert_eq!(
                    ships_stations_void::player_credits(world),
                    SPARE_CR,
                    "factions_sandbox: the player keeps the spare"
                );
                assert_eq!(world.resource::<FactionsRuntime>().picked, Some(cast.war));
                assert!(
                    named(world, FACTIONS_CEASEFIRE).is_none(),
                    "factions_sandbox: a Neutral has no Ceasefire section"
                );
                info!(
                    "factions_sandbox: PASS Ceasefire: {} reads Neutral, {price} cr moved from \
                     the player to SHOP ({before} cr before the press), the row stays picked",
                    cast.war.name()
                );
            })
            .until(frames(1))
            .add();
        shoot_both(script, "factions-ceasefire")
    }
}
