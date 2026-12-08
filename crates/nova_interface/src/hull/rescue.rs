//! The Hull pane's Distress block: the SOS call a stranded open-world player
//! can place, and the call while it runs.
//!
//! The block shows while the player ship flies undocked in the open world,
//! with no station berth under way, and is stranded ([`rescue_quote`]): no
//! working thruster, flight computer or free docking port. A ship that lost
//! only its guns flies and docks, so it is not stranded, and a hull built
//! with no thruster, as a station, is not stranded for want of one. The
//! block, framed in the Danger tone, tags why (`NO DRIVE`, `NO CONTROLLER`,
//! `NO PORT`) and gives one Total, what the rescue would charge now; its
//! hover holds the bill (the fee, each rebuild's share and the time). A
//! full-width Call SOS ends it. A click asks
//! [`find_rescue_station`] for the nearest station that answers and places
//! the [`ShipRescueCall`]; no station answering tags Call SOS `NO STATION`. A
//! ship whose only thruster, flight computer or port is live but not working,
//! with no lost one to rebuild, has Call SOS tagged `NO FIX`: the rescue
//! rebuilds lost sections only, and would dock a ship that still cannot fly.
//! While the call runs the block shows its time left, its bar and Cancel;
//! the running part is the only sign of a placed or cancelled call. The call
//! runs on the game clock, which this pane stops.
//!
//! In flight the HUD's `CALL SOS` chip ([`CallSosObjective`]) shows by the
//! offer's rule ([`rescue_offer`]): stranded, before any call. It hides while
//! a call runs and once the ship flies, docks or berths. It places nothing.
//!
//! Touch this module when changing how the pane offers, shows or cancels a
//! rescue call.

use std::borrow::Cow;

use avian3d::prelude::Position;
use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::Meters3;
use nova_gameplay::prelude::*;
use nova_hud::prelude::CallSosObjective;
use nova_scenario::prelude::{OpenWorldSession, StationBerth};
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{
        bar, button, control_row, metrics, spawn_block, spawn_kv, tag, text, verb_row, Bar,
        RowAlign, TextRole, ThemedBorder, ThemedFill, ThemedRoleBorder, Tooltip, VerbGate,
    },
    theme::{UiColorType, BORDER_W},
    widget::ButtonSpec,
};
use nova_world_base::prelude::find_rescue_station;

use super::{sections::ShipSectionCodes, HullRuntime};

/// The Distress block, hidden unless the player ship is stranded or runs a
/// call.
#[derive(Component)]
pub(crate) struct HullRescueBlock;

/// A part of [`HullRescueBlock`] that shows only in one state.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HullRescuePart {
    /// The SOS offer: why the ship is stranded, the bill and Call SOS.
    Offer,
    /// The running call: its time, bar and Cancel.
    Running,
}

/// A live text of [`HullRescueBlock`].
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HullRescueField {
    /// The credits the call would take now.
    Total,
    /// The game seconds the running call has left.
    Time,
}

/// The tag of one reason the ship is stranded, shown while it holds.
#[derive(Component)]
pub(crate) struct HullRescueReason(StrandedType);

/// The Total row, whose hover holds the bill.
#[derive(Component)]
pub(crate) struct HullRescueBill;

/// The Call SOS button.
#[derive(Component)]
pub(crate) struct HullSosCall;

/// The alpha of the Danger fill behind the Distress block: a tint that
/// keeps its text readable.
const DISTRESS_FILL_ALPHA: f32 = 0.08;

/// The running call's progress bar.
#[derive(Component)]
pub(crate) struct HullRescueBar;

/// Call SOS's tag when no station answers.
pub(crate) const RESCUE_NO_STATION: &str = "NO STATION";

/// Build the Distress block: the offer and the running call, filled by
/// [`update_hull_rescue`].
pub(crate) fn spawn_hull_rescue(panel: &mut ChildSpawnerCommands) {
    let mut block = spawn_block(
        panel,
        "Distress",
        (HullRescueBlock, Name::new("HullRescue")),
    );
    // A Danger frame round the whole block in place of the block rule, so
    // the offer reads apart from every other block of the column.
    block
        .remove::<ThemedRoleBorder>()
        .insert((
            ThemedBorder::new(UiColorType::Danger),
            ThemedFill::alpha(UiColorType::Danger, DISTRESS_FILL_ALPHA),
            BackgroundColor(Color::NONE),
        ))
        .entry::<Node>()
        .and_modify(|mut node| {
            node.display = Display::None;
            node.border = UiRect::all(Val::Px(BORDER_W));
            node.padding = UiRect::all(Val::Px(metrics::GAP));
        });
    block.with_children(|block| {
        block
            .spawn((
                HullRescuePart::Offer,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(metrics::GAP),
                    ..default()
                },
            ))
            .with_children(|offer| {
                offer
                    .spawn(control_row(JustifyContent::FlexStart))
                    .with_children(|tags| {
                        for (reason, word) in [
                            (StrandedType::NoThruster, "NO DRIVE"),
                            (StrandedType::NoFlightComputer, "NO CONTROLLER"),
                            (StrandedType::NoDockingPort, "NO PORT"),
                        ] {
                            tags.spawn((HullRescueReason(reason), tag(word, UiColorType::Danger)));
                        }
                    });
                // The hover sits on a box round the value: a tooltip adds its
                // panel as a child, and a text node with a child lays out empty.
                spawn_kv(
                    offer,
                    "Total",
                    (
                        HullRescueBill,
                        Tooltip::default(),
                        Node::default(),
                        children![(HullRescueField::Total, text("", TextRole::Value))],
                    ),
                );
                offer.spawn(verb_row(RowAlign::Start)).with_children(|row| {
                    row.spawn((
                        HullSosCall,
                        Name::new("HullSosCall"),
                        button(ButtonSpec::control("Call SOS").danger().fill()),
                        VerbGate::Ready,
                    ))
                    .observe(on_sos_button);
                });
            });
        block
            .spawn((
                HullRescuePart::Running,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(metrics::GAP),
                    ..default()
                },
            ))
            .with_children(|running| {
                spawn_kv(
                    running,
                    "SOS",
                    (HullRescueField::Time, text("", TextRole::Value)),
                );
                running.spawn((HullRescueBar, bar(0.0, UiColorType::Accent)));
                running.spawn(verb_row(RowAlign::End)).with_children(|row| {
                    row.spawn((
                        Name::new("HullSosCancel"),
                        button(ButtonSpec::control("Cancel").ghost()),
                    ))
                    .observe(on_sos_cancel_button);
                });
            });
    });
}

/// The player ship the block reads, when it flies a designed hull.
fn player_ship(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .iter(world)
        .next()
}

/// The SOS the open world offers `player` before any call: its quote, or
/// `None` while a call runs, a station berth is under way, or
/// [`rescue_quote`] offers none (docked, or not stranded). The Distress
/// offer and the HUD's `CALL SOS` chip show by this one rule.
fn rescue_offer(world: &World, player: Entity) -> Option<RescueQuote> {
    (world.contains_resource::<OpenWorldSession>()
        && world.get::<ShipRescueCall>(player).is_none()
        && world.get::<StationBerth>(player).is_none())
    .then(|| rescue_quote(world, player))
    .flatten()
}

/// Show the HUD's `CALL SOS` chip while the player ship has an SOS offer
/// ([`rescue_offer`]), and hide it otherwise.
pub(crate) fn show_call_sos_objective(world: &mut World) {
    let shown = player_ship(world).is_some_and(|player| rescue_offer(world, player).is_some());
    if world.resource::<CallSosObjective>().shown() != shown {
        world.resource_mut::<CallSosObjective>().show(shown);
    }
}

/// Show the offer while the open-world player ship is stranded, the running
/// call while it runs, and nothing otherwise; fill the tags, the texts, Call
/// SOS's gate and the bar. A `NO STATION` tag lasts while the offer shows.
pub(crate) fn update_hull_rescue(world: &mut World) {
    let player = player_ship(world);
    let mut texts = Vec::new();
    let mut reasons = Vec::new();
    let mut progress = 0.0;
    let mut call_gate = VerbGate::Ready;
    let mut bill = String::new();
    let state = match player {
        Some(player) => match world.get::<ShipRescueCall>(player) {
            Some(call) => {
                texts.push((
                    HullRescueField::Time,
                    format!("{:.0} s", call.remaining_secs().ceil()),
                ));
                progress = call.progress();
                Some(HullRescuePart::Running)
            }
            None => match rescue_offer(world, player) {
                Some(quote) => {
                    texts.push((HullRescueField::Total, cr_text(quote.bill.charged_cr)));
                    bill = rescue_bill_lines(world, player, &quote);
                    reasons.clone_from(&quote.reasons);
                    call_gate = if !quote.unfixed.is_empty() {
                        VerbGate::Tagged("NO FIX")
                    } else {
                        world
                            .resource::<HullRuntime>()
                            .rescue_refused
                            .map_or(VerbGate::Ready, VerbGate::Tagged)
                    };
                    Some(HullRescuePart::Offer)
                }
                None => None,
            },
        },
        None => None,
    };
    if state != Some(HullRescuePart::Offer)
        && world.resource::<HullRuntime>().rescue_refused.is_some()
    {
        world.resource_mut::<HullRuntime>().rescue_refused = None;
    }
    let show = |node: &mut Node, shown: bool| {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    };
    let mut q_block = world.query_filtered::<&mut Node, With<HullRescueBlock>>();
    for mut node in q_block.iter_mut(world) {
        show(&mut node, state.is_some());
    }
    let mut q_part = world.query::<(&HullRescuePart, &mut Node)>();
    for (part, mut node) in q_part.iter_mut(world) {
        show(&mut node, state == Some(*part));
    }
    let mut q_reason = world.query::<(&HullRescueReason, &mut Node)>();
    for (reason, mut node) in q_reason.iter_mut(world) {
        show(&mut node, reasons.contains(&reason.0));
    }
    let mut q_text = world.query::<(&HullRescueField, &mut Text)>();
    for (field, mut text) in q_text.iter_mut(world) {
        if let Some((_, value)) = texts.iter().find(|(shown, _)| shown == field) {
            if text.0 != *value {
                text.0.clone_from(value);
            }
        }
    }
    let mut q_bill = world.query_filtered::<&mut Tooltip, With<HullRescueBill>>();
    for mut tooltip in q_bill.iter_mut(world) {
        if tooltip.0 != bill {
            tooltip.0.clone_from(&bill);
        }
    }
    let mut q_gate = world.query_filtered::<&mut VerbGate, With<HullSosCall>>();
    for mut gate in q_gate.iter_mut(world) {
        gate.set_if_neq(call_gate.clone());
    }
    let mut q_bar = world.query_filtered::<&mut Bar, With<HullRescueBar>>();
    for mut bar in q_bar.iter_mut(world) {
        if bar.0 != progress {
            bar.0 = progress;
        }
    }
}

/// The section codes of `player`, for a quote [`rescue_quote`] planned.
fn rescue_codes(world: &World, player: Entity) -> Cow<'_, ShipSectionCodes> {
    let design = world
        .get::<ShipDesignSections>(player)
        .expect("rescue_quote read the design");
    ShipSectionCodes::of(world.get::<ShipSectionCodes>(player), design)
}

/// The bill of `quote` for the Total's hover, one line each: the fee, each
/// rebuild by its section code and its share of the charge, and the call's
/// time. The lines sum to the Total, so a balance short of the bill shows
/// what each part takes of what is paid.
fn rescue_bill_lines(world: &World, player: Entity, quote: &RescueQuote) -> String {
    let codes = rescue_codes(world, player);
    let fee = quote.bill.charged_cr.min(RESCUE_FEE_CR);
    let mut lines = vec![format!("Fee {}", cr_text(fee))];
    for (section, charge) in quote.chain.iter().zip(quote.bill.section_charges_cr()) {
        let code = codes
            .get(section)
            .expect("a rescue chain section is a design section");
        lines.push(format!("Rebuild {code} {}", cr_text(charge)));
    }
    lines.push(format!("Time {RESCUE_SECS:.0} s"));
    lines.join("\n")
}

/// Place the rescue call of `player`: the nearest station that answers and
/// the chain [`rescue_quote`] plans now. The running part shows the call. A
/// ship docked or berthing, no longer stranded, or one the chain cannot fix
/// places nothing: the block hides or tags Call SOS already. No station
/// answering tags Call SOS `NO STATION`.
pub(crate) fn place_rescue_call(world: &mut World, player: Entity) {
    if world.get::<ShipRescueCall>(player).is_some()
        || world.get::<DockedShip>(player).is_some()
        || world.get::<StationBerth>(player).is_some()
    {
        return;
    }
    let Some(quote) = rescue_quote(world, player) else {
        return;
    };
    if !quote.unfixed.is_empty() {
        info!(
            "place_rescue_call: refused; nothing lost to rebuild for {:?}",
            quote.unfixed
        );
        return;
    }
    let Some(from) = world
        .get::<Position>(player)
        .map(|position| Meters3::from_engine(position.0))
    else {
        return;
    };
    let station = match find_rescue_station(world, from) {
        Ok(Some(station)) => station,
        Ok(None) => {
            world.resource_mut::<HullRuntime>().rescue_refused = Some(RESCUE_NO_STATION);
            return;
        }
        Err(fault) => {
            error!("place_rescue_call: the station search failed: {fault}");
            world.resource_mut::<HullRuntime>().rescue_refused = Some(RESCUE_NO_STATION);
            return;
        }
    };
    let codes = rescue_codes(world, player);
    let chain = quote
        .chain
        .iter()
        .map(|section| RescueRebuild {
            section: section.clone(),
            code: codes
                .get(section)
                .expect("a rescue chain section is a design section")
                .to_string(),
        })
        .collect();
    drop(codes);
    info!(
        "place_rescue_call: SOS to station {}, rebuilding {:?}",
        station.id, quote.chain
    );
    world.entity_mut(player).insert(ShipRescueCall::new(
        station.id,
        station.civilization,
        station.spawn,
        chain,
    ));
}

/// Place the call when the SOS button is clicked.
fn on_sos_button(_activate: On<Activate>, mut commands: Commands) {
    commands.queue(|world: &mut World| {
        if let Some(player) = player_ship(world) {
            place_rescue_call(world, player);
        }
    });
}

/// Cancel the running call when its Cancel button is clicked; the block
/// offers SOS again.
fn on_sos_cancel_button(
    _activate: On<Activate>,
    mut commands: Commands,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    if let Ok(player) = q_player.single() {
        commands.trigger(RescueCallCancelRequest { entity: player });
    }
}
