//! The Hull page's side column: the Hull panel's hull summary, and the
//! Section panel for the picked section.
//!
//! The Hull panel names the flown ship (or the hull an offer's Info shows,
//! read-only) and the hull's integrity; the Hull view's tones show which
//! sections are damaged or lost. The craft queue at the column's foot is
//! `super::queue`'s.
//!
//! The Section panel shows the picked section: its code, name, a state chip
//! while it is damaged and its integrity bar, then Type, Size, Mass and any
//! removal refund. The selected section's running Repair or pending Rebuild
//! shows here with Cancel, even if the ship is undocked. Other blocks are
//! shown only while their verbs work here: Control (the family icon, keys
//! and Rebind), Repair (the plate amount and integrity gain), and a separate
//! Remove button. A refused removal
//! retains its tooltip. The amount line reads `0 / 0` and Repair is
//! disabled while the hold has no free plate. A lost section picked on the
//! Hull view shows its head and authored parts, with the Rebuild block
//! (`super::rebuild`) only while the ship is docked with a station that
//! rebuilds, and the Remove button alone, docked or not, while the run shows
//! Refit (`super::delete`).
//!
//! A need of the Repair and Rebuild cards that is short reads pending while
//! the craft queue's output and a craft that can be queued where the ship is
//! would cover it ([`card_craft`]). The compact Craft block is read-only:
//! it shows the accepted steps or the refusal, not a second transaction.
//! A card that is hidden or short of nothing plans nothing.
//!
//! Touch this module when changing what the side column shows for the ship
//! or a section.

use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{spawn_binding_chips, NovaHudAssets};
use nova_input::prelude::{BindingChip, InputBindings};
use nova_ship::prelude::{
    claim_parts, claimed_hold, section_mass, CraftStations, DesignSection, HeldPart, RepairJob,
    RepairJobCancelRequest, RepairWorkType, ShipCraftQueue, ShipRepairJobs, ShipRescueCall,
};
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{HullRenameTargetType, OwnedHulls};

use super::{
    delete::{lost_remove_cancel_refusal, lost_remove_reason, on_hull_delete_button},
    rebuild::{
        parts_refusal_reason, HullRebuildCard, HullRebuildVerb, StationSite, StationSiteType,
    },
    scene::*,
    sections::*,
};
use crate::{
    craft::{
        craft_amount, parts_build, player_site, queue_output_units, queue_pending_g,
        recipe_ingredient, spawn_parts_plan, take_craft_inputs, CraftSite, LivePlan, PartsPlanView,
        PartsRefusalType, PlayerCraftQuery,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::InventoryShips,
    pane::gated_verb,
    rename::{editing, rename_title, RenameEdits, RenamePlaceType},
};

/// The name of the Hull panel's summary, for driven runs.
pub const HULL_SUMMARY: &str = "HullSummary";
/// The name of the Section panel's head, for driven runs.
pub const HULL_SECTION_HEAD: &str = "HullSectionHead";
/// The name of the Repair block's recipe card, for driven runs.
pub const HULL_REPAIR_CARD: &str = "HullRepairCard";
/// The name prefix of the selected job's Cancel, followed by its section code.
pub const HULL_JOB_CANCEL_PREFIX: &str = "HullRepairCancel-";
/// The name of the Control row's keys, for driven runs: a keycap child is
/// named `Keycap: <key>`, a key with no art is its text.
pub const HULL_CONTROL: &str = "HullControl";

/// The Hull panel's summary, with what it last drew so it rebuilds only on
/// a change.
#[derive(Component, Default)]
pub(crate) struct HullSummary(Option<SummaryView>);

/// What the Hull panel's summary shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SummaryView {
    /// The head tag: Station for a station hull, else Ship.
    kind: &'static str,
    name: String,
    hull_pct: u32,
    /// The hull its title renames: the controlled hull while the
    /// player owns it; `None` for a hull shown read-only or a hire.
    rename: Option<HullRenameTargetType>,
}

/// The Section panel's head, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullSectionHead(Option<SectionHeadView>);

/// What the Section panel's head shows: a live section, or a lost one.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SectionHeadView {
    code: String,
    name: String,
    chip: Option<(&'static str, StateChipType)>,
    /// The integrity and its tone; `None` for a lost section.
    integrity: Option<(f32, UiColorType)>,
    family: SectionIconType,
    size: String,
    mass: String,
    parts: Vec<(ItemDesignId, u32)>,
    refund: BTreeMap<ItemDesignId, u32>,
}

/// The Control row's family icon and keys, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullControlKeys(Option<(SectionIconType, Vec<BindingChip>)>);

/// The Repair block's recipe card, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullRepairCard(Option<RepairCardView>);

/// The selected section's job block, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullSectionJob(Option<SectionJobView>);

#[derive(Clone, Debug, PartialEq)]
struct SectionJobView {
    ship: Entity,
    section: String,
    code: String,
    /// Plates fitted and queued; absent for a pending Rebuild.
    plates: Option<(u32, u32)>,
}

/// The selected plate job's bar, updated without rebuilding its Cancel button.
#[derive(Component)]
pub(crate) struct HullSectionJobBar;

/// What the Repair card shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RepairCardView {
    code: String,
    family: SectionIconType,
    need: u32,
    tally: RecipeTallyType,
    secs: u32,
    from: f32,
    to: f32,
    /// The Craft block under the card, while a plate is missing.
    craft: Option<PartsPlanView>,
}

/// What the Repair and Rebuild cards plan their missing parts with: the
/// player's craft site and queue, as the Hull Catalogue reads them. A system
/// takes it as an `Option`, absent before content loads. It writes the holds
/// [`InventoryShips`] writes, so it shares a `ParamSet` with a system's own
/// hold query.
#[derive(SystemParam)]
pub(crate) struct CardPlanner<'w, 's> {
    ships: InventoryShips<'w, 's>,
    q_player: PlayerCraftQuery<'w, 's>,
    stations: CraftStations<'w, 's>,
    recipes: Res<'w, GameRecipes>,
    /// A player ship with its hold: [`player_site`] panics without one,
    /// which a ship swap shows for a frame.
    q_hold: Query<'w, 's, (), (With<PlayerSpaceshipMarker>, With<ShipInventory>)>,
}

/// For a card that needs `parts` and counts as held the player's free hold
/// and `stock`: the queued and craftable units of each part, each capped at
/// what is still short, and the Craft block of what is missing. No part is
/// craftable while [`PartsBuild::plan`] refuses the card's missing parts, as
/// the Hull Catalogue then shows Unavailable. Empty with no planner or no
/// craft site: a card that plans nothing passes no planner.
///
/// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
pub(super) fn card_craft(
    planner: Option<&CardPlanner>,
    parts: &BTreeMap<ItemDesignId, u32>,
    stock: Option<&ShipInventory>,
    icons: &InterfaceIcons,
) -> (BTreeMap<ItemDesignId, (u32, u32)>, Option<PartsPlanView>) {
    let Some((planner, site)) = planner
        .filter(|planner| !planner.q_hold.is_empty())
        .and_then(|planner| {
            let site = player_site(&planner.ships, &planner.q_player, &planner.stations)?;
            Some((planner, site))
        })
    else {
        return (BTreeMap::new(), None);
    };
    let (repairs, queue, _) = planner
        .q_player
        .get(site.ship)
        .expect("player_site read this ship");
    let (_, hold, ..) = planner.ships.ship(site.ship);
    let own = repairs.map_or_else(|| hold.clone(), |repairs| repairs.free_hold(hold));
    let empty = ShipInventory::default();
    let stock = stock.unwrap_or(&empty);
    let recipes = &*planner.recipes;
    let items = planner.ships.items();
    let build = parts_build(recipes, parts, (&own, stock, None), queue, &site);
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let plan = build
        .wants()
        .then(|| build.plan(recipes, items, &site, pending_g));
    let craftable = matches!(plan, Some(Ok(_)));
    let cover = parts
        .iter()
        .map(|(item, &need)| {
            let short = need
                .saturating_sub(own.count(item))
                .saturating_sub(stock.count(item));
            let queued = queue
                .map_or(0, |queue| queue_output_units(queue, recipes, item))
                .min(short);
            let craft = if craftable {
                build.units(item).0.min(short - queued)
            } else {
                0
            };
            (item.clone(), (queued, craft))
        })
        .collect();
    let plan = plan.map(|plan| match plan {
        Ok(plan) => PartsPlanView::Ready(LivePlan::of(&plan, recipes, items, &site, icons)),
        Err(refusal) => PartsPlanView::Refused(parts_refusal_reason(&refusal, items)),
    });
    (cover, plan)
}

impl CardPlanner<'_, '_> {
    /// Parts already queued, capped at what the two holds do not cover.
    pub(super) fn queued_parts(
        &self,
        parts: &BTreeMap<ItemDesignId, u32>,
        stock: Option<&ShipInventory>,
    ) -> BTreeMap<ItemDesignId, u32> {
        let Some((pair, (repairs, Some(queue), _))) = self
            .ships
            .ship_pair()
            .and_then(|pair| Some((pair, self.q_player.get(pair.own).ok()?)))
        else {
            return BTreeMap::new();
        };
        let (_, hold, ..) = self.ships.ship(pair.own);
        let free = repairs.map_or_else(|| hold.clone(), |repairs| repairs.free_hold(hold));
        parts
            .iter()
            .map(|(item, need)| {
                let short = need
                    .saturating_sub(free.count(item))
                    .saturating_sub(stock.map_or(0, |stock| stock.count(item)));
                (
                    item.clone(),
                    queue_output_units(queue, &self.recipes, item).min(short),
                )
            })
            .collect()
    }

    /// The plan of the actual Rebuild press and its output left for the job.
    pub(super) fn rebuild_plan_view(
        &self,
        site: &CraftSite,
        plan: &CraftPlan,
        icons: &InterfaceIcons,
    ) -> (PartsPlanView, BTreeMap<ItemDesignId, u32>) {
        let mut units = BTreeMap::<_, u32>::new();
        for step in &plan.steps {
            let recipe = self.recipes.design(&step.recipe);
            let given = recipe
                .output_count()
                .saturating_mul(step.batches)
                .saturating_sub(step.feeds.values().copied().sum());
            let output = units.entry(recipe.output_item().clone()).or_default();
            *output = output.saturating_add(given);
        }
        (
            PartsPlanView::Ready(LivePlan::of(
                plan,
                &self.recipes,
                self.ships.items(),
                site,
                icons,
            )),
            units,
        )
    }

    /// The craft a Rebuild press of `job` queues with the station's `stock`:
    /// `job` claims behind the running jobs ([`claim_parts`]), and what it is
    /// short after the station's stock is planned at the player's craft site
    /// with the job's held claim set aside. `Ok(None)` when nothing is left
    /// to craft. Refused as [`PartsBuild::plan`] refuses, or as uncraftable
    /// with no craft site.
    ///
    /// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
    pub(super) fn rebuild_parts_plan(
        &self,
        job: &RepairJob,
        stock: &ShipInventory,
    ) -> Result<Option<(CraftSite, CraftPlan)>, PartsRefusalType> {
        let site = (!self.q_hold.is_empty())
            .then(|| player_site(&self.ships, &self.q_player, &self.stations))
            .flatten();
        let Some(site) = site else {
            let (item, count) = job
                .needs()
                .into_iter()
                .next()
                .expect("a rebuild short of parts needs a part");
            return Err(PartsRefusalType::Uncraftable { item, count });
        };
        let (repairs, queue, _) = self
            .q_player
            .get(site.ship)
            .expect("player_site read this ship");
        let (_, hold, ..) = self.ships.ship(site.ship);
        let recipes = &*self.recipes;
        let mut jobs = repairs.cloned().unwrap_or_default();
        jobs.push(job.clone());
        let claim = claim_parts(&jobs, hold, queue, recipes, None)
            .pop()
            .expect("one claim per job");
        if claim.short.is_empty() {
            return Ok(None);
        }
        let mut parts = claim.held.clone();
        for (item, count) in &claim.short {
            *parts.entry(item.clone()).or_insert(0) += count;
        }
        let own = claimed_hold(hold, &claim.held);
        let build = parts_build(recipes, &parts, (&own, stock, None), None, &site);
        if !build.wants() {
            return Ok(None);
        }
        let items = self.ships.items();
        let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
        let plan = build.plan(recipes, items, &site, pending_g)?;
        Ok(Some((site, plan)))
    }

    /// The units of each part that the job of section `section` on `ship`
    /// claims of the craft queue's output, as [`claim_parts`] shares it in
    /// press order. Empty while `ship` has no such job or no queue.
    pub(super) fn job_queued(&self, ship: Entity, section: &str) -> BTreeMap<ItemDesignId, u32> {
        let Ok((Some(jobs), Some(queue), _)) = self.q_player.get(ship) else {
            return BTreeMap::new();
        };
        let Some(index) = jobs.0.iter().position(|job| job.section == section) else {
            return BTreeMap::new();
        };
        let (_, hold, ..) = self.ships.ship(ship);
        let recipes = &*self.recipes;
        let claim = claim_parts(jobs, hold, Some(queue), recipes, None).swap_remove(index);
        let mut queued = BTreeMap::new();
        for (id, units) in claim.steps {
            let step = queue
                .steps
                .iter()
                .find(|step| step.id == id)
                .expect("a claim names a step of the queue");
            *queued
                .entry(recipes.design(&step.recipe).output_item().clone())
                .or_insert(0) += units;
        }
        queued
    }

    /// Take `plan`'s inputs, fees and buys at `site`, as a Craft does.
    pub(super) fn take(&mut self, site: &CraftSite, plan: &CraftPlan) {
        take_craft_inputs(&mut self.ships, site, plan);
    }
}

/// A read-only parts plan under Repair or Rebuild.
pub(super) fn spawn_card_craft(area: &mut ChildSpawnerCommands, plan: &PartsPlanView) {
    area.spawn(divider());
    area.spawn(block_header("Craft", ""));
    spawn_parts_plan(area, plan);
}

fn recovery_rows() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The width of the Hull head's name, and of its field while open: a longer
/// name ends in an ellipsis.
const HEAD_NAME_W: f32 = 320.0;

/// Build the Hull panel's summary: [`update_hull_summary`] fills it.
pub(crate) fn spawn_hull_summary(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        HullSummary::default(),
        Name::new(HULL_SUMMARY),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        },
    ));
}

/// Build the Section panel's facts, recovery job, and action blocks.
pub(crate) fn spawn_hull_section_panel(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        HullSectionHead::default(),
        Name::new(HULL_SECTION_HEAD),
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        },
    ));
    panel
        .spawn((
            HullSectionJob::default(),
            Name::new("HullSectionJob"),
            block(),
        ))
        .entry::<Node>()
        .and_modify(|mut node| node.display = Display::None);
    // One row with no head: the section's family icon and its keys as
    // Settings draws them, then Rebind.
    panel
        .spawn((HullPanelField::Control, block()))
        .with_children(|block| {
            block
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(metrics::GAP),
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        HullControlKeys::default(),
                        Name::new(HULL_CONTROL),
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(metrics::GAP_S),
                            row_gap: Val::Px(metrics::GAP_S),
                            flex_grow: 1.0,
                            min_width: Val::Px(0.0),
                            ..default()
                        },
                    ));
                    row.spawn((
                        HullPanelButton::Rebind,
                        Name::new("HullRebind"),
                        button(ButtonSpec::control("Rebind")),
                        VerbGate::Hidden,
                    ))
                    .observe(on_hull_rebind_button);
                });
        });
    panel
        .spawn((HullPanelField::RepairForm, block()))
        .with_children(|form| {
            spawn_block_header(form, "Repair", "", |slot| {
                gated_verb(
                    slot,
                    "HullRepair".to_string(),
                    ButtonSpec::control("Repair"),
                    VerbGate::Disabled,
                )
                .insert(HullPanelButton::Repair)
                .observe(on_hull_repair_button);
            });
            form.spawn((
                HullRepairQuantity,
                amount_row(AmountSpec::new("HullRepair").start(craft_amount(0, 0))),
            ))
            .observe(on_hull_repair_amount);
            form.spawn((
                HullRepairCard::default(),
                Name::new(HULL_REPAIR_CARD),
                recovery_rows(),
            ));
        });
    panel
        .spawn((HullPanelField::Salvage, Name::new("HullSalvage"), block()))
        .with_children(|area| {
            area.spawn((HullPanelField::Rebuild, recovery_rows()))
                .with_children(|rebuild| {
                    spawn_block_header(rebuild, "Rebuild", "", |slot| {
                        slot.spawn((
                            HullRebuildVerb,
                            Node {
                                display: Display::None,
                                ..default()
                            },
                        ));
                    });
                    rebuild.spawn((HullRebuildCard::default(), recovery_rows()));
                });
            area.spawn((
                HullPanelButton::Delete,
                Name::new("HullDelete"),
                button(ButtonSpec::control("Remove").danger()),
                VerbGate::Hidden,
                Tooltip::default(),
            ))
            .observe(on_hull_delete_button)
            .entry::<Node>()
            .and_modify(|mut node| node.align_self = AlignSelf::FlexEnd);
        });
}

/// The hull's integrity in whole percent: the sum of the sections' hit
/// points over the sum of their pools. A hull with no pool reads 100.
pub(crate) fn hull_percent<'a>(healths: impl IntoIterator<Item = &'a Health>) -> u32 {
    let (current, max) = healths
        .into_iter()
        .fold((0.0_f32, 0.0_f32), |(current, max), health| {
            (
                current + health.current.clamp(0.0, health.max),
                max + health.max,
            )
        });
    if max <= 0.0 {
        return 100;
    }
    (current / max * 100.0).round().clamp(0.0, 100.0) as u32
}

/// Rebuild the Hull panel's summary when the ship or its integrity change.
pub(crate) fn update_hull_summary(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    mut q_summary: Query<(Entity, &mut HullSummary)>,
    (hulls, q_rename): (OwnedHulls, RenameEdits),
) {
    if !runtime.active {
        return;
    }
    let Some((ship, name)) = sections.ship() else {
        return;
    };
    let rename = (!sections.read_only())
        .then(|| hulls.resolve(&HullRenameTargetType::Live(ship)))
        .flatten();
    let views = sections.collect();
    let view = SummaryView {
        kind: if sections.shows_station() {
            "Station"
        } else {
            "Ship"
        },
        name: name.unwrap_or_default(),
        hull_pct: hull_percent(views.iter().filter_map(|view| view.health.as_ref())),
        rename,
    };
    for (entity, mut shown) in &mut q_summary {
        if shown.0.as_ref() == Some(&view) {
            continue;
        }
        // A rebuild would drop a name typed into the hull's title field and
        // its commit.
        let same_hull = shown
            .0
            .as_ref()
            .is_some_and(|drawn| drawn.rename.is_some() && drawn.rename == view.rename);
        if same_hull && editing(&q_rename, RenamePlaceType::Hull) {
            continue;
        }
        commands.entity(entity).despawn_children();
        let drawn = view.clone();
        commands.entity(entity).with_children(|summary| {
            let mut head = match drawn.rename.clone() {
                // One line that never wraps: the name gives way first and
                // ends in an ellipsis, the pen stays beside it.
                Some(target) => {
                    let mut head = summary.spawn((
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(metrics::GAP),
                            min_height: px(metrics::CONTROL_H),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ));
                    head.with_children(|head| {
                        // A set width, not a cap: the open title hides the
                        // name, and a field in a cell sized to its content
                        // folds to the name's width.
                        head.spawn((
                            Node {
                                width: px(HEAD_NAME_W),
                                min_width: px(0),
                                flex_shrink: 1.0,
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                            Pickable::IGNORE,
                        ))
                        .with_child(rename_title(
                            target,
                            &drawn.name,
                            RenamePlaceType::Hull,
                        ));
                    });
                    head
                }
                None => summary.spawn(detail_head(&drawn.name, "")),
            };
            head.with_children(|head| {
                head.spawn(tag(drawn.kind, UiColorType::TextSecondary))
                    .entry::<Node>()
                    .and_modify(|mut node| node.margin.left = Val::Auto);
            });
            spawn_kv(
                summary,
                "Hull",
                text(format!("{}%", drawn.hull_pct), TextRole::Value),
            );
        });
        shown.0 = Some(view.clone());
    }
}

/// The head chip of a live section: Disabled while it does nothing,
/// Critical at a quarter or less, Damaged under full, none at full.
fn status_chip(view: &HullSectionView) -> Option<(&'static str, StateChipType)> {
    match view.status() {
        "neutralized" => Some(("Disabled", StateChipType::Off)),
        "critical" => Some(("Critical", StateChipType::Fault)),
        _ if view.integrity().is_some_and(|f| f < 1.0) => Some(("Damaged", StateChipType::Waiting)),
        _ => None,
    }
}

/// A section's size, its collider's full extent in cells as `WxHxD`: `3x2x1`.
/// `extent` is the full side length per axis; a capsule or a cylinder gives its
/// bounding box. Whole cells show bare, a part cell to one place (`0.5x0.5x0.5`).
pub(crate) fn size_text(extent: Vec3) -> String {
    format!(
        "{}x{}x{}",
        tenths_text(extent.x),
        tenths_text(extent.y),
        tenths_text(extent.z)
    )
}

/// A value whole bare (`3`), else to the tenth (`4.2`).
fn tenths_text(value: f32) -> String {
    if (value - value.round()).abs() < 0.05 {
        format!("{:.0}", value.round())
    } else {
        format!("{value:.1}")
    }
}

/// The unit a section's mass shows in. One physics mass unit is one tonne: a
/// section's mass is its collider's volume times its authored density, so a
/// solid 1x1x1 cell at density 1.0 weighs 1 t.
pub(crate) const MASS_UNIT: &str = "t";

/// A physics mass as the panel shows it, before its [`MASS_UNIT`]: the
/// tonnes whole bare (`9`), else to the tenth (`0.1`).
pub(crate) fn mass_text(mass: f32) -> String {
    tenths_text(mass)
}

/// The plates a Repair card asks for: the draft while the hold covers at
/// least one plate, else what a full repair takes, so a `0 / 0` amount
/// still reads what the section needs and how short the hold is.
pub(crate) fn repair_card_need(
    health: Option<&Health>,
    disabled: bool,
    requested: Option<u32>,
    stock: u32,
) -> u32 {
    let full = plate_repair_limit(health, disabled, u32::MAX);
    match requested {
        Some(requested) if requested > 0 && plate_repair_limit(health, disabled, stock) > 0 => {
            requested.min(full)
        }
        _ => full,
    }
}

/// Spawn a Section panel head from `view`: the code, name, chip and
/// Section tag, the integrity bar, then Type, Size, Mass and any parts.
pub(crate) fn spawn_section_head(
    parent: &mut ChildSpawnerCommands,
    view: &SectionHeadView,
    items: Option<&GameItems>,
    icons: &InterfaceIcons,
) {
    parent
        .spawn(detail_head(&view.code, &view.name))
        .with_children(|head| {
            if let Some((word, state)) = view.chip {
                head.spawn(state_chip(word, state));
            }
            head.spawn(tag("Section", UiColorType::TextSecondary))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
        });
    if let Some((fraction, tone)) = view.integrity {
        parent
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(0.0),
                    ..default()
                })
                .with_child(bar(fraction, tone));
                row.spawn(text(format!("{:.0}%", fraction * 100.0), TextRole::Value));
            });
    }
    spawn_kv(parent, "Type", text(view.family.label(), TextRole::Value));
    spawn_kv(parent, "Size", text(view.size.clone(), TextRole::Value));
    spawn_kv(parent, "Mass", value_unit(view.mass.clone(), MASS_UNIT));
    if !view.parts.is_empty() {
        let items = items.expect("a selected lost design has loaded item content");
        spawn_authored_parts(
            parent,
            view.parts.iter().map(|(item, count)| (item, *count)),
            items,
            icons,
        );
    }
    if !view.refund.is_empty() {
        let items = items.expect("a removal refund has loaded item content");
        let step = RecipePlanStep {
            needs: vec![RecipeNeed::count(
                &view.code,
                icons.section(view.family),
                view.family.color(),
                1,
            )],
            credit: None,
            over: "+".to_string(),
            time_tip: None,
            progress: None,
            out: RecipePlanOutputType::Refund(
                view.refund
                    .iter()
                    .map(|(item, &count)| {
                        let design = items.design(item);
                        icons.recipe_need(
                            &design.name,
                            design.category,
                            count,
                            RecipeTallyType::Count,
                        )
                    })
                    .collect(),
            ),
        };
        parent.spawn((
            Name::new("HullSectionRefund"),
            recipe_plan(vec![step], RecipePlanColumns::PANEL),
        ));
    }
}

/// The head of the live section `view`.
fn live_head(view: &HullSectionView, refund: BTreeMap<ItemDesignId, u32>) -> SectionHeadView {
    SectionHeadView {
        code: view.code.clone(),
        name: view.name.clone(),
        chip: status_chip(view),
        integrity: Some((view.integrity().unwrap_or(1.0), view.status_color())),
        family: SectionIconType::of(view.kind),
        size: size_text(view.half_extents * 2.0),
        mass: mass_text(view.mass),
        parts: Vec::new(),
        refund,
    }
}

/// The head of the lost design section `section`, under `code`.
pub(crate) fn lost_head(code: String, section: &DesignSection) -> SectionHeadView {
    let collider = section.config.base.collider.unwrap_or_default();
    SectionHeadView {
        code,
        name: section.config.base.name.clone(),
        chip: Some(("Missing", StateChipType::Off)),
        integrity: None,
        family: SectionIconType::of(section.config.kind.class()),
        size: size_text(collider.aabb_half_extents() * 2.0),
        mass: mass_text(section_mass(&section.config)),
        parts: section
            .config
            .base
            .build
            .parts
            .iter()
            .map(|(item, count)| (item.clone(), *count))
            .collect(),
        refund: BTreeMap::new(),
    }
}

pub(super) fn spawn_authored_parts<'a>(
    parent: &mut ChildSpawnerCommands,
    parts: impl ExactSizeIterator<Item = (&'a ItemDesignId, u32)>,
    items: &GameItems,
    icons: &InterfaceIcons,
) {
    if parts.len() == 0 {
        return;
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(metrics::GAP_S),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|column| {
            for (item, count) in parts {
                column.spawn(recipe_plan_need(recipe_ingredient(
                    items.design(item),
                    count,
                    RecipeTallyType::Count,
                    icons,
                    false,
                )));
            }
        });
}

/// Refresh the Section panel's blocks from the current selection: show
/// each block while its verb works here, gate each verb, and cache the
/// enabled flags for the observers and the key hints.
///
/// Controls shows while the section takes a binding, Repair while the
/// selection has repairable damage and no job, Rebuild while a lost section
/// is picked, Remove while the ship is docked at a station that refits.
///
/// The Repair amount line runs from 1 to what the hold and the missing
/// integrity allow, or reads `0 / 0` while the hold has no free plate. A
/// selection change, damage to a full selected section or the player ship's
/// inventory arriving resets the draft to Max. A hidden block's field lets
/// go of the keyboard.
#[expect(
    clippy::too_many_arguments,
    reason = "one system writing every gate of the panel"
)]
pub(crate) fn update_hull_panel(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    sections: HullSections,
    input_bindings: Res<InputBindings>,
    (icons, hud_assets): (Res<InterfaceIcons>, Option<Res<NovaHudAssets>>),
    mut q_keys: Query<(Entity, &mut HullControlKeys)>,
    mut q_part: Query<(&HullPanelField, &mut Node)>,
    mut q_verb: Query<(
        Entity,
        &HullPanelButton,
        &mut VerbGate,
        Option<&mut Tooltip>,
        Has<Selected>,
    )>,
    mut q_amount: Query<(Entity, &mut Amount), With<HullRepairQuantity>>,
    q_children: Query<&Children>,
    q_focused: Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    q_inventory: Query<
        (
            &ShipInventory,
            Option<&ShipRepairJobs>,
            Option<&ShipRescueCall>,
            Option<&ShipCraftQueue>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    (site, items, recipes): (
        StationSite,
        Option<Res<GameItems>>,
        Option<Res<GameRecipes>>,
    ),
    held: Res<HeldPart>,
) {
    if !runtime.active {
        return;
    }
    // A live pick takes the panel from a lost one.
    if runtime.selected.is_some() && runtime.selected_lost.is_some() {
        runtime.selected_lost = None;
    }
    let selected = runtime
        .selected
        .and_then(|sel| sections.collect().into_iter().find(|v| v.entity == sel));

    // Mid-transition (a fresh spawn or a ship swap) the pane can be active a
    // frame before the player ship's ShipInventory exists; render the
    // no-section state rather than panic on a query the scene has not
    // caught up to yet.
    let inventory = q_inventory.single().ok();
    let stock = inventory.map_or(0, |(inventory, jobs, ..)| free_plates(inventory, jobs));
    // A section under repair shows its job instead of a second Repair form.
    let busy = |view: &HullSectionView| {
        inventory
            .and_then(|(_, jobs, ..)| jobs)
            .is_some_and(|jobs| jobs.0.iter().any(|job| job.entity() == Some(view.entity)))
    };
    let selected = inventory.and(selected);
    if runtime.repair_target != runtime.selected {
        runtime.requested_plates = selected
            .as_ref()
            .map(|view| plate_repair_limit(view.health.as_ref(), view.disabled, stock));
        if runtime.selected.is_none()
            || (inventory.is_some()
                && selected.as_ref().is_none_or(|view| {
                    plate_repair_limit(view.health.as_ref(), view.disabled, u32::MAX) > 0
                }))
        {
            runtime.repair_target = runtime.selected;
        }
    }
    let limit = selected.as_ref().map_or(0, |view| {
        plate_repair_limit(view.health.as_ref(), view.disabled, stock)
    });
    // The draft follows the amount row: plates arriving at `0 / 0` open it
    // at Max, as a selection does, and a draft past a shrunk limit drops to
    // it. Otherwise Repair and P would ask a count the row does not show.
    if let Some(draft) = runtime.requested_plates.filter(|_| limit > 0) {
        let shown = if draft == 0 { limit } else { draft.min(limit) };
        if shown != draft {
            runtime.requested_plates = Some(shown);
        }
    }
    let requested = runtime.requested_plates;
    let actions = match (&selected, requested) {
        (Some(view), Some(requested)) => panel_action_state(view, requested, stock),
        _ => PanelActions::none(),
    };
    // A hull shown read-only names its section and its condition, no more.
    let read_only = sections.read_only();
    let repairable = selected
        .as_ref()
        .filter(|_| !read_only)
        .filter(|view| !busy(view))
        .is_some_and(|view| plate_repair_limit(view.health.as_ref(), view.disabled, u32::MAX) > 0);
    // An UNBOUND weapon is the one that most needs a key, so a section that
    // takes a binding offers Rebind with or without one.
    let rebind = !read_only
        && selected
            .as_ref()
            .is_some_and(|view| view.bindings.is_some());
    let control = selected.as_ref().filter(|_| !read_only).and_then(|view| {
        view.binding_chips(&input_bindings)
            .map(|chips| (SectionIconType::of(view.kind), chips))
    });
    let lost = !read_only && runtime.selected_lost.is_some() && site.gate(StationSiteType::Docked);
    runtime.panel_repair_enabled = actions.repair_enabled;
    runtime.panel_repairable = repairable;
    runtime.panel_rebind_enabled = rebind;
    // A picked lost section has no delete verdict: its Remove reads the lost
    // rule, wherever the ship is.
    let lost_remove = runtime
        .selected_lost
        .as_deref()
        .filter(|_| !read_only && held.0.is_none() && site.refit_shown())
        .and_then(|picked| {
            let resolved = site.resolve(StationSiteType::Refit)?;
            let still_lost = resolved.lost().any(|section| section.id == picked);
            still_lost.then(|| {
                let call = inventory.and_then(|(_, _, call, _)| call);
                let cancel = inventory.and_then(|(hold, jobs, _, queue)| {
                    lost_remove_cancel_refusal(
                        picked,
                        jobs,
                        hold,
                        queue,
                        items.as_deref(),
                        recipes.as_deref(),
                    )
                });
                resolved.lost_remove_refusal(call, cancel, picked)
            })
        });
    let (remove_gate, remove_reason) = match lost_remove {
        Some(None) => (VerbGate::Ready, String::new()),
        Some(Some(refusal)) => (VerbGate::Disabled, lost_remove_reason(refusal)),
        None => (
            runtime.delete_gate(),
            match &runtime.delete_verdict {
                Some(Err(refusal)) => refusal.reason.clone(),
                _ => String::new(),
            },
        ),
    };

    for (field, mut node) in &mut q_part {
        let shown = match field {
            HullPanelField::Control => control.is_some(),
            HullPanelField::RepairForm => repairable,
            HullPanelField::Rebuild => lost,
            HullPanelField::Salvage => lost || remove_gate != VerbGate::Hidden,
            // `update_hull_rebind_prompt` owns the banner.
            HullPanelField::RebindPrompt => continue,
        };
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }

    // Measured keycaps land after the first draw: their arrival redraws.
    let glyphs_changed = hud_assets
        .as_ref()
        .is_some_and(|assets| assets.is_changed());
    let glyphs = hud_assets.as_deref().map(|assets| &assets.key_glyphs);
    for (entity, mut drawn) in &mut q_keys {
        if drawn.0 == control && !glyphs_changed {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some((family, chips)) = &control {
            commands.entity(entity).with_children(|keys| {
                keys.spawn(cell_icon(icons.section(*family), family.color()));
                spawn_binding_chips(keys, chips, glyphs, UiColorType::TextBody, None);
            });
        }
        drawn.0.clone_from(&control);
    }

    for (entity, button, mut gate, tooltip, lit) in &mut q_verb {
        let wanted = match button {
            HullPanelButton::Repair if actions.repair_enabled => VerbGate::Ready,
            HullPanelButton::Repair => VerbGate::Disabled,
            HullPanelButton::Rebind if rebind => VerbGate::Ready,
            HullPanelButton::Rebind => VerbGate::Hidden,
            HullPanelButton::Delete => remove_gate.clone(),
        };
        gate.set_if_neq(wanted);
        if let (HullPanelButton::Delete, Some(mut tooltip)) = (button, tooltip) {
            if tooltip.0 != remove_reason {
                tooltip.0.clone_from(&remove_reason);
            }
        }
        if *button == HullPanelButton::Rebind {
            // Lit while the capture waits, so the panel shows what owns the keys.
            let armed = runtime.rebinding.is_some();
            if armed && !lit {
                commands.entity(entity).insert(Selected);
            } else if !armed && lit {
                commands.entity(entity).remove::<Selected>();
            }
        }
    }

    for (row, mut amount) in &mut q_amount {
        let wanted = craft_amount(requested.unwrap_or(0), limit);
        if *amount != wanted {
            *amount = wanted;
        }
        if !repairable {
            for part in q_children.iter_descendants(row) {
                if q_focused.contains(part) {
                    commands.entity(part).remove::<TextFieldFocused>();
                }
            }
        }
    }
}

/// Refresh the selected section's facts and refund, and the Repair card,
/// when their live inputs change.
#[expect(
    clippy::too_many_arguments,
    reason = "the section facts and Repair card share the selection and hold"
)]
pub(crate) fn update_hull_section_views(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    site: StationSite,
    items: Option<Res<GameItems>>,
    icons: Res<InterfaceIcons>,
    mut holds: ParamSet<(
        Query<(&ShipInventory, Option<&ShipRepairJobs>), With<PlayerSpaceshipMarker>>,
        Option<CardPlanner>,
    )>,
    mut q_head: Query<(Entity, &mut HullSectionHead)>,
    mut q_card: Query<(Entity, &mut HullRepairCard)>,
) {
    if !runtime.active {
        return;
    }
    let selected = runtime
        .selected
        .and_then(|sel| sections.collect().into_iter().find(|v| v.entity == sel));
    let head = match (&selected, runtime.selected_lost.as_deref()) {
        (Some(view), _) => {
            let refund = runtime
                .delete_verdict
                .as_ref()
                .filter(|_| items.is_some() && !sections.read_only())
                .map(|verdict| match verdict {
                    Ok(parts) => parts.clone(),
                    Err(refusal) => refusal.parts.clone(),
                })
                .unwrap_or_default();
            Some(live_head(view, refund))
        }
        (None, Some(lost)) if !sections.read_only() => {
            site.resolve(StationSiteType::Docked).and_then(|resolved| {
                let section = resolved.design.get(lost)?;
                let code = resolved.codes().get(lost)?.to_string();
                Some(lost_head(code, section))
            })
        }
        _ => None,
    };
    for (entity, mut shown) in &mut q_head {
        if shown.0 == head {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(head) = &head {
            commands
                .entity(entity)
                .with_children(|parent| spawn_section_head(parent, head, items.as_deref(), &icons));
        }
        shown.0.clone_from(&head);
    }

    // `GameItems` is absent only before content loads, when there is no
    // plate to name and no removal to plan.
    let Some(items) = items.as_deref() else {
        return;
    };
    let stock = holds
        .p0()
        .single()
        .map_or(0, |(inventory, jobs)| free_plates(inventory, jobs));
    let planner = holds.p1();
    let card = selected.as_ref().map(|view| {
        let health = view.health.as_ref();
        let need = repair_card_need(health, view.disabled, runtime.requested_plates, stock);
        let from = view.integrity().unwrap_or(1.0);
        let to = plan_plate_repair(health, view.disabled, need, u32::MAX)
            .ok()
            .zip(health)
            .map_or(from, |(repair, health)| {
                (repair.current / health.max).clamp(0.0, 1.0)
            });
        let plate_id = ItemDesignId::from(ItemRoleType::HullPlate);
        let parts = BTreeMap::from([(plate_id.clone(), need)]);
        // The Catalogue view and a hidden Repair form show no card.
        let plan_parts =
            runtime.view != HullViewType::Catalogue && runtime.panel_repairable && need > stock;
        let (cover, craft_rows) = card_craft(
            planner.as_ref().filter(|_| plan_parts),
            &parts,
            None,
            &icons,
        );
        let (queued, craft) = cover.get(&plate_id).copied().unwrap_or_default();
        RepairCardView {
            code: view.code.clone(),
            family: SectionIconType::of(view.kind),
            need,
            tally: RecipeTallyType::CountPending {
                have: stock,
                queued,
                craft,
            },
            secs: (PLATE_REPAIR_SECS * need as f32).round() as u32,
            from,
            to,
            craft: craft_rows,
        }
    });
    for (entity, mut shown) in &mut q_card {
        if shown.0 == card {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(card) = &card {
            commands.entity(entity).with_children(|area| {
                let plate = items.design(&ItemDesignId::from(ItemRoleType::HullPlate));
                area.spawn(recipe_plan(
                    vec![repair_card_spec(card, plate, &icons)],
                    RecipePlanColumns::PANEL,
                ));
                if let Some(rows) = &card.craft {
                    spawn_card_craft(area, rows);
                }
            });
        }
        shown.0.clone_from(&card);
    }
}

/// Show only the job of the selected section of the controlled hull.
/// Repair follows the live entity; Rebuild follows the lost design id and
/// does not depend on the docked Rebuild form.
pub(crate) fn update_hull_section_job(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    subject: Res<HullViewSubject>,
    q_ship: Query<
        (Entity, Option<&ShipRepairJobs>, Option<&ShipSectionCodes>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_codes: Query<&SectionCode>,
    mut q_block: Query<(Entity, &mut HullSectionJob, &mut Node)>,
    mut q_bar: Query<&mut TimeBar, With<HullSectionJobBar>>,
) {
    let selected = (runtime.active
        && runtime.view() == HullViewType::Sections
        && subject.0 == HullSubjectType::Player)
        .then(|| {
            let (ship, jobs, codes) = q_ship.single().ok()?;
            let jobs = jobs?;
            if let Some(entity) = runtime.selected {
                let job = jobs.0.iter().find(|job| job.entity() == Some(entity))?;
                Some((ship, job, q_codes.get(entity).ok()?.0.as_str()))
            } else {
                let job = jobs.get(runtime.selected_lost.as_deref()?)?;
                let code = codes
                    .and_then(|codes| codes.get(&job.section))
                    .unwrap_or(&job.code);
                matches!(job.work, RepairWorkType::Rebuild { .. }).then_some((ship, job, code))
            }
        })
        .flatten();
    let view = selected.map(|(ship, job, code)| SectionJobView {
        ship,
        section: job.section.clone(),
        code: code.to_string(),
        plates: match job.work {
            RepairWorkType::Plates { spent, queued, .. } => Some((spent, queued)),
            RepairWorkType::Rebuild { .. } => None,
        },
    });
    let run = selected.map(|(_, job, _)| TimeBar {
        progress: job.progress(),
        left_secs: job.remaining_secs(),
    });
    if let Some(run) = run {
        for mut bar in &mut q_bar {
            bar.set_if_neq(run);
        }
    }
    for (entity, mut drawn, mut node) in &mut q_block {
        if drawn.0 == view {
            continue;
        }
        commands.entity(entity).despawn_children();
        node.display = if let Some((view, run)) = view.as_ref().zip(run) {
            commands
                .entity(entity)
                .with_children(|block| spawn_section_job(block, view, run));
            Display::Flex
        } else {
            Display::None
        };
        drawn.0.clone_from(&view);
    }
}

fn spawn_section_job(block: &mut ChildSpawnerCommands, view: &SectionJobView, run: TimeBar) {
    let (title, count) = match view.plates {
        Some((spent, queued)) => ("Repair in progress", format!("{spent} / {queued} plates")),
        None => ("Rebuild pending", String::new()),
    };
    spawn_block_header(block, title, count, |slot| {
        gated_verb(
            slot,
            format!("{HULL_JOB_CANCEL_PREFIX}{}", view.code),
            ButtonSpec::row("Cancel"),
            VerbGate::Ready,
        )
        .observe(on_cancel_button(view.ship, view.section.clone()));
    });
    if view.plates.is_some() {
        block.spawn((HullSectionJobBar, time_bar(run)));
    }
}

/// Cancel the job on section `section` of `player` when its Cancel button is clicked.
fn on_cancel_button(
    player: Entity,
    section: String,
) -> impl FnMut(On<Activate>, Option<Res<SoundBank<UiSfx>>>, Commands) {
    move |_activate, bank, mut commands| {
        commands.trigger(RepairJobCancelRequest {
            entity: player,
            section: section.clone(),
        });
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// The Repair card for `card`: the plates in, the seconds over the arrow,
/// the section's integrity from and to out, with its gain bar.
fn repair_card_spec(
    card: &RepairCardView,
    plate: &ItemDesign,
    icons: &InterfaceIcons,
) -> RecipePlanStep {
    RecipePlanStep {
        needs: vec![recipe_ingredient(plate, card.need, card.tally, icons, true)],
        credit: None,
        over: format!("{} s", card.secs),
        time_tip: None,
        progress: None,
        out: RecipePlanOutputType::Repair(RecipeOut {
            name: card.code.clone(),
            icon: icons.section(card.family),
            tone: card.family.color(),
            line: vec![
                (format!("{:.0}%", card.from * 100.0), true),
                (" to ".to_string(), false),
                (format!("{:.0}%", card.to * 100.0), true),
            ],
            gain: Some((card.from, (card.to - card.from).max(0.0))),
        }),
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use nova_ship::prelude::SectionCollider;

    use super::{mass_text, size_text, MASS_UNIT};

    #[test]
    fn a_cuboid_shows_its_full_extent_in_cells() {
        let cuboid = SectionCollider::Cuboid {
            size: Vec3::new(3.0, 3.0, 1.0),
        };
        assert_eq!(size_text(cuboid.aabb_half_extents() * 2.0), "3x3x1");
        let mount = SectionCollider::Cuboid {
            size: Vec3::splat(0.5),
        };
        assert_eq!(size_text(mount.aabb_half_extents() * 2.0), "0.5x0.5x0.5");
    }

    #[test]
    fn a_capsule_shows_its_bounding_extent() {
        // Radius 0.5 and a 1-cell segment along Y: 1 wide, 2 tall, 1 deep.
        let capsule = SectionCollider::Capsule {
            radius: 0.5,
            length: 1.0,
        };
        assert_eq!(size_text(capsule.aabb_half_extents() * 2.0), "1x2x1");
    }

    #[test]
    fn mass_shows_the_physics_mass_in_tonnes() {
        assert_eq!(MASS_UNIT, "t");
        let cell = SectionCollider::default();
        assert_eq!(mass_text(cell.volume()), "1");
        let slab = SectionCollider::Cuboid {
            size: Vec3::new(3.0, 3.0, 1.0),
        };
        assert_eq!(mass_text(slab.volume()), "9");
        // A PDC mount: a 0.5-cell cube is 0.125 t.
        let mount = SectionCollider::Cuboid {
            size: Vec3::splat(0.5),
        };
        assert_eq!(mass_text(mount.volume()), "0.1");
    }
}
