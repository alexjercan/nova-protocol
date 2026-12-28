//! The Hull pane's Distress block: the SOS call a stranded player can place
//! in a generated world, and the call while it runs.
//!
//! The block shows while the player ship flies undocked in a generated world,
//! New Game's or a scenario's, with no station berth under way, and is stranded ([`rescue_quote`]): no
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
//! While the call runs the block shows its time-left bar and Cancel;
//! the running part is the only sign of a placed or cancelled call. The call
//! runs on the game clock.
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
use nova_scenario::prelude::StationBerth;
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{
        button, control_row, metrics, spawn_block, spawn_kv, tag, text, time_bar, verb_row,
        RowAlign, TextRole, ThemedBorder, ThemedFill, ThemedRoleBorder, TimeBar, Tooltip, VerbGate,
    },
    theme::{UiColorType, BORDER_W},
    widget::ButtonSpec,
};
use nova_world::prelude::WorldConfig;
use nova_world_base::prelude::{find_rescue_station, NovaLayeredWorld};

use super::{HullRuntime, HullViewType};
use crate::observe::{DistressView, VerbView};

/// The Distress block, hidden unless the player ship is stranded or runs a
/// call.
#[derive(Component)]
pub(crate) struct HullRescueBlock;

/// A part of [`HullRescueBlock`] that shows only in one state.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HullRescuePart {
    /// The SOS offer: why the ship is stranded, the bill and Call SOS.
    Offer,
    /// The running call: its time-left bar and Cancel.
    Running,
}

/// The offer's Total: the credits the call would take now.
#[derive(Component)]
pub(crate) struct HullRescueTotal;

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

/// The running call's time-left bar.
#[derive(Component)]
pub(crate) struct HullRescueBar;

/// Call SOS's tag when no station answers.
pub(crate) const RESCUE_NO_STATION: &str = "NO STATION";

/// The name of Call SOS.
const HULL_SOS_CALL: &str = "HullSosCall";
/// The name of the running call's Cancel.
const HULL_SOS_CANCEL: &str = "HullSosCancel";

/// The tag of each reason the ship is stranded, in the order they show.
const STRANDED_TAGS: [(StrandedType, &str); 3] = [
    (StrandedType::NoThruster, "NO DRIVE"),
    (StrandedType::NoFlightComputer, "NO CONTROLLER"),
    (StrandedType::NoDockingPort, "NO PORT"),
];

/// What the Distress block last drew, kept in [`HullRuntime`] by
/// [`update_hull_rescue`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RescueView {
    part: HullRescuePart,
    reasons: Vec<StrandedType>,
    total: Option<String>,
    bill: String,
    call_gate: VerbGate,
    run: TimeBar,
}

impl RescueView {
    /// The block as drawn.
    pub(super) fn observe(&self) -> DistressView {
        match self.part {
            HullRescuePart::Offer => DistressView {
                state: "offer",
                reasons: STRANDED_TAGS
                    .iter()
                    .filter(|(reason, _)| self.reasons.contains(reason))
                    .map(|(_, word)| *word)
                    .collect(),
                total: self.total.clone(),
                bill: self.bill.clone(),
                left: None,
                verb: VerbView::gated(
                    "Call SOS",
                    HULL_SOS_CALL.to_string(),
                    &self.call_gate,
                    String::new(),
                )
                .expect("Call SOS never hides"),
            },
            HullRescuePart::Running => DistressView {
                state: "running",
                reasons: Vec::new(),
                total: None,
                bill: String::new(),
                left: Some(self.run.left_text()),
                verb: VerbView::gated(
                    "Cancel",
                    HULL_SOS_CANCEL.to_string(),
                    &VerbGate::Ready,
                    String::new(),
                )
                .expect("a ready verb shows"),
            },
        }
    }
}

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
                        for (reason, word) in STRANDED_TAGS {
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
                        children![(HullRescueTotal, text("", TextRole::Value))],
                    ),
                );
                offer.spawn(verb_row(RowAlign::Start)).with_children(|row| {
                    row.spawn((
                        HullSosCall,
                        Name::new(HULL_SOS_CALL),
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
                    (HullRescueBar, time_bar(TimeBar::default())),
                );
                running.spawn(verb_row(RowAlign::End)).with_children(|row| {
                    row.spawn((
                        Name::new(HULL_SOS_CANCEL),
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

/// The SOS a generated world offers `player` before any call: its quote, or
/// `None` while a call runs, a station berth is under way, or
/// [`rescue_quote`] offers none (docked, or not stranded). The Distress
/// offer and the HUD's `CALL SOS` chip show by this one rule.
fn rescue_offer(world: &World, player: Entity) -> Option<RescueQuote> {
    (world.contains_resource::<WorldConfig<NovaLayeredWorld>>()
        && world.get::<ShipRescueCall>(player).is_none()
        && world.get::<StationBerth>(player).is_none())
    .then(|| rescue_quote(world, player))
    .flatten()
}

/// Run condition: the Hull pane's Sections view is on screen (where the
/// Distress block lives), or a `NO STATION` refusal is held and must clear
/// when the offer ends.
pub(crate) fn hull_rescue_active(runtime: Res<HullRuntime>) -> bool {
    (runtime.active && runtime.view() == HullViewType::Sections) || runtime.rescue_refused.is_some()
}

/// Run condition: the HUD owns [`CallSosObjective`] and either a generated
/// world is armed or the chip is still shown and must clear on exit.
pub(crate) fn sos_objective_active(
    world: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    sos: Option<Res<CallSosObjective>>,
) -> bool {
    sos.is_some_and(|sos| world.is_some() || sos.shown())
}

type SosPlayerQuery<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static ShipDesignSections>,
        Option<&'static Children>,
        Has<ShipRescueCall>,
        Has<StationBerth>,
        Has<DockedShip>,
    ),
    (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
>;

type SosSectionQuery<'w, 's> = Query<
    'w,
    's,
    (
        Has<ThrusterSectionMarker>,
        Has<ControllerSectionMarker>,
        Has<DockingSectionMarker>,
        Has<DockedPort>,
    ),
    (With<SectionMarker>, Without<SectionInactiveMarker>),
>;

/// Show the HUD's `CALL SOS` chip while the player ship has an SOS offer
/// ([`rescue_offer`]), and hide it otherwise. Runs without building the
/// rebuild chain or rescue bill, matching [`rescue_offer`]'s availability rule.
pub(crate) fn show_call_sos_objective(
    world: Option<Res<WorldConfig<NovaLayeredWorld>>>,
    q_player: SosPlayerQuery,
    q_sections: SosSectionQuery,
    mut sos: ResMut<CallSosObjective>,
) {
    let shown = world.is_some()
        && q_player.iter().next().is_some_and(
            |(design, children, has_call, has_berth, has_docked)| {
                if has_call || has_berth || has_docked {
                    return false;
                }
                let Some(design) = design else {
                    return false;
                };
                let mut facts = StrandedFacts::default();
                for child in children.into_iter().flatten() {
                    if let Ok((thruster, computer, docking, docked)) = q_sections.get(*child) {
                        facts.working_thruster |= thruster;
                        facts.working_computer |= computer;
                        facts.free_port |= docking && !docked;
                        if facts.working_thruster && facts.working_computer && facts.free_port {
                            return false;
                        }
                    }
                }
                if !facts.working_thruster {
                    facts.driveless_design = design
                        .0
                        .iter()
                        .all(|section| section.config.kind.class() != SectionClass::Thruster);
                }
                !stranded_reasons(facts).is_empty()
            },
        );
    if sos.shown() != shown {
        sos.show(shown);
    }
}

/// Show the offer while a generated world's player ship is stranded, the running
/// call while it runs, and nothing otherwise; fill the tags, the Total, Call
/// SOS's gate and the time-left bar. A `NO STATION` tag lasts while the
/// offer shows.
pub(crate) fn update_hull_rescue(world: &mut World) {
    let player = player_ship(world);
    let mut total = None;
    let mut reasons = Vec::new();
    let mut run = TimeBar::default();
    let mut call_gate = VerbGate::Ready;
    let mut bill = String::new();
    let state = match player {
        Some(player) => match world.get::<ShipRescueCall>(player) {
            Some(call) => {
                run = TimeBar {
                    progress: call.progress(),
                    left_secs: Some(call.remaining_secs()),
                };
                Some(HullRescuePart::Running)
            }
            None => match rescue_offer(world, player) {
                Some(quote) => {
                    total = Some(cr_text(quote.bill.charged_cr));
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
    if let Some(total) = &total {
        let mut q_total = world.query_filtered::<&mut Text, With<HullRescueTotal>>();
        for mut text in q_total.iter_mut(world) {
            if text.0 != *total {
                text.0.clone_from(total);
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
    let mut q_bar = world.query_filtered::<&mut TimeBar, With<HullRescueBar>>();
    for mut bar in q_bar.iter_mut(world) {
        bar.set_if_neq(run);
    }
    let drawn = state.map(|part| RescueView {
        part,
        reasons,
        total,
        bill,
        call_gate,
        run,
    });
    let mut runtime = world.resource_mut::<HullRuntime>();
    if runtime.rescue != drawn {
        runtime.rescue = drawn;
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
