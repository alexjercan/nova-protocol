//! The Hull page's side column: the Hull panel's hull summary, and the
//! Section panel for the picked section.
//!
//! The Hull panel names the flown ship (or the hull an offer's Info shows,
//! read-only), the hull's integrity, and how many
//! sections are damaged and how many are missing, each only above zero. Its
//! In progress table (`super::repair_jobs`) and Missing table
//! (`super::rebuild`) follow, each only while it has a row.
//!
//! The Section panel shows the picked section: its code, name, a state chip
//! while it is damaged and its integrity bar, then Type, Size and Mass. Its
//! blocks follow, each shown only while its verb works here: the Control
//! row with no head (the family icon, the keys as Settings draws them, and
//! Rebind), Repair as a recipe card (the hull plates in, the
//! seconds over the arrow, the section's integrity out) over the plate
//! amount line and Repair, and Remove with no head: a recipe card (the
//! section's code in, the parts a removal gives back out as `xN`, no out
//! tile while it gives none) over the Remove verb on its own row. A removal
//! the full hold refuses shows the hold's free / needed mass in place of the
//! card; any other refusal shows the verb alone. The amount line reads
//! `0 / 0` and Repair is disabled while the hold has no free plate. A lost
//! section picked in the Missing table shows its head and the Rebuild block
//! (`super::rebuild`) in place of these.
//!
//! Touch this module when changing what the side column shows for the ship
//! or a section.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_hud::prelude::{spawn_binding_chips, NovaHudAssets};
use nova_input::prelude::{BindingChip, InputBindings};
use nova_ship::prelude::{section_mass, DesignSection, RepairJobKey, ShipRepairJobs};
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::{HullRenameTargetType, OwnedHulls};

use super::{
    delete::on_hull_delete_button,
    rebuild::{HullRebuildCard, StationSite},
    scene::*,
    sections::*,
};
use crate::{
    craft::craft_amount,
    icons::{InterfaceIcons, SectionIconType},
    inventory::category_color,
    pane::gated_verb,
    rename::{editing, rename_title, RenameEdits, RenamePlaceType},
};

/// The name of the Hull panel's summary, for driven runs.
pub const HULL_SUMMARY: &str = "HullSummary";
/// The name of the Section panel's head, for driven runs.
pub const HULL_SECTION_HEAD: &str = "HullSectionHead";
/// The name of the Repair block's recipe card, for driven runs.
pub const HULL_REPAIR_CARD: &str = "HullRepairCard";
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
    damaged: usize,
    /// The lost design sections; `None` for a hull shown read-only, which
    /// has no design to lose from.
    missing: Option<usize>,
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
}

/// The Control row's family icon and keys, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullControlKeys(Option<(SectionIconType, Vec<BindingChip>)>);

/// The Repair block's recipe card, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullRepairCard(Option<RepairCardView>);

/// What the Repair card shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RepairCardView {
    code: String,
    family: SectionIconType,
    plate: String,
    category: ItemCategoryType,
    need: u32,
    have: u32,
    secs: u32,
    from: f32,
    to: f32,
}

/// What the Remove block shows over its verb: the card of an allowed
/// removal, or the hold a full hold cannot fit its parts in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SalvageShown {
    /// The section with `code` and `family`, and the positive parts its
    /// removal gives back, which may be none.
    Parts {
        code: String,
        family: SectionIconType,
        parts: BTreeMap<ItemDesignId, u32>,
    },
    /// The grams the parts need and the grams the hold has free.
    Hold { need_g: u64, free_g: u64 },
}

/// The Remove block's card or Hold line, with what it last drew: `None`
/// while it draws nothing.
#[derive(Component, Default)]
pub(crate) struct HullSalvageRows(Option<SalvageShown>);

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

/// Build the Section panel's selection content: the head and the Controls,
/// Repair, Rebuild and Remove blocks. [`update_hull_panel`] shows the
/// blocks and gates their verbs; [`update_hull_section_views`] and
/// `super::rebuild::update_hull_rebuild_card` fill them.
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
    spawn_block(panel, "Repair", HullPanelField::RepairForm).with_children(|form| {
        form.spawn((
            HullRepairCard::default(),
            Name::new(HULL_REPAIR_CARD),
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            },
        ));
        form.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: Val::Px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|line| {
            line.spawn((
                HullRepairQuantity,
                amount_row(AmountSpec::new("HullRepair").start(craft_amount(0, 0))),
            ))
            .observe(on_hull_repair_amount)
            .entry::<Node>()
            .and_modify(|mut node| {
                node.flex_grow = 1.0;
                node.min_width = Val::Px(0.0);
            });
            // The repair job's start plays the cue.
            gated_verb(
                line,
                "HullRepair".to_string(),
                ButtonSpec::control("Repair").primary(),
                VerbGate::Disabled,
            )
            .insert(HullPanelButton::Repair)
            .observe(on_hull_repair_button);
        });
    });
    spawn_block(panel, "Rebuild", HullPanelField::Rebuild).with_children(|block| {
        block.spawn((
            HullRebuildCard::default(),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            },
        ));
    });
    // Last, as the one verb that takes a section away. The verb stands
    // outside `HullSalvageRows`, so a redraw keeps its entity and observer.
    panel
        .spawn((HullPanelField::Salvage, Name::new("HullSalvage"), block()))
        .with_children(|block| {
            block.spawn((
                HullSalvageRows::default(),
                Node {
                    display: Display::None,
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            block.spawn(verb_row(RowAlign::End)).with_children(|row| {
                row.spawn((
                    HullPanelButton::Delete,
                    Name::new("HullDelete"),
                    button(ButtonSpec::control("Remove").danger()),
                    VerbGate::Hidden,
                ))
                .observe(on_hull_delete_button);
            });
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

/// `count` and its unit: `1 section`, `2 sections`.
fn sections_unit(count: usize) -> &'static str {
    if count == 1 {
        "section"
    } else {
        "sections"
    }
}

/// Rebuild the Hull panel's summary when the ship, its integrity or its
/// damaged or missing count change.
pub(crate) fn update_hull_summary(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    site: StationSite,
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
    let missing = (!sections.read_only()).then(|| {
        site.resolve(StationServiceType::Rebuild)
            .map_or(0, |resolved| resolved.lost().count())
    });
    let view = SummaryView {
        kind: if sections.shows_station() {
            "Station"
        } else {
            "Ship"
        },
        name: name.unwrap_or_default(),
        hull_pct: hull_percent(views.iter().filter_map(|view| view.health.as_ref())),
        damaged: views
            .iter()
            .filter(|view| view.integrity().is_some_and(|f| f < 1.0))
            .count(),
        missing,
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
            // A zero count says nothing the player can act on: no row.
            if drawn.damaged > 0 {
                spawn_kv(
                    summary,
                    "Damaged",
                    value_unit(drawn.damaged.to_string(), sections_unit(drawn.damaged)),
                );
            }
            if let Some(missing) = drawn.missing.filter(|missing| *missing > 0) {
                spawn_kv(
                    summary,
                    "Missing",
                    value_unit(missing.to_string(), sections_unit(missing)),
                );
            }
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
/// section's mass is its collider's volume at `SECTION_DENSITY` (one), so a
/// solid 1x1x1 cell weighs 1 t.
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
/// Section tag, the integrity bar, then Type, Size and Mass.
pub(crate) fn spawn_section_head(parent: &mut ChildSpawnerCommands, view: &SectionHeadView) {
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
}

/// The head of the live section `view`.
fn live_head(view: &HullSectionView) -> SectionHeadView {
    SectionHeadView {
        code: view.code.clone(),
        name: view.name.clone(),
        chip: status_chip(view),
        integrity: Some((view.integrity().unwrap_or(1.0), view.status_color())),
        family: SectionIconType::of(view.kind),
        size: size_text(view.half_extents * 2.0),
        mass: mass_text(view.mass),
    }
}

/// The head of the lost design section `section`, under `code`.
pub(crate) fn lost_head(code: String, section: &DesignSection) -> SectionHeadView {
    let collider = section.config.base.collider.unwrap_or_default();
    SectionHeadView {
        code,
        name: section.config.base.name.clone(),
        chip: Some(("Missing", StateChipType::Fault)),
        integrity: None,
        family: SectionIconType::of(section.config.kind.class()),
        size: size_text(collider.aabb_half_extents() * 2.0),
        mass: mass_text(section_mass(&section.config)),
    }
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
    mut q_verb: Query<(Entity, &HullPanelButton, &mut VerbGate, Has<Selected>)>,
    mut q_amount: Query<(Entity, &mut Amount), With<HullRepairQuantity>>,
    q_children: Query<&Children>,
    q_focused: Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    q_inventory: Query<(&ShipInventory, Option<&ShipRepairJobs>), With<PlayerSpaceshipMarker>>,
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
    let stock = inventory.map_or(0, |(inventory, jobs)| free_plates(inventory, jobs));
    // A section under repair takes no second job: its Repair block hides
    // and the In progress row shows the running one.
    let busy = |view: &HullSectionView| {
        inventory
            .and_then(|(_, jobs)| jobs)
            .is_some_and(|jobs| jobs.get(&RepairJobKey::Section(view.entity)).is_some())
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
    let lost = !read_only && runtime.selected_lost.is_some();
    runtime.panel_repair_enabled = actions.repair_enabled;
    runtime.panel_repairable = repairable;
    runtime.panel_rebind_enabled = rebind;
    let delete_gate = runtime.delete_gate();

    for (field, mut node) in &mut q_part {
        let shown = match field {
            HullPanelField::Control => control.is_some(),
            HullPanelField::RepairForm => repairable,
            HullPanelField::Rebuild => lost,
            HullPanelField::Salvage => delete_gate != VerbGate::Hidden,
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

    for (entity, button, mut gate, lit) in &mut q_verb {
        let wanted = match button {
            HullPanelButton::Repair if actions.repair_enabled => VerbGate::Ready,
            HullPanelButton::Repair => VerbGate::Disabled,
            HullPanelButton::Rebind if rebind => VerbGate::Ready,
            HullPanelButton::Rebind => VerbGate::Hidden,
            HullPanelButton::Delete => delete_gate.clone(),
        };
        gate.set_if_neq(wanted);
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

/// Rebuild the Section panel's head, the Repair card and the Remove card or
/// Hold line when what they show changes: the picked section (live or lost),
/// its integrity, the plate draft and the free plates, and what a removal
/// gives back.
#[expect(
    clippy::too_many_arguments,
    reason = "the head and the two cards each read the selection and the hold"
)]
pub(crate) fn update_hull_section_views(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    sections: HullSections,
    site: StationSite,
    items: Option<Res<GameItems>>,
    icons: Res<InterfaceIcons>,
    q_inventory: Query<(&ShipInventory, Option<&ShipRepairJobs>), With<PlayerSpaceshipMarker>>,
    mut q_head: Query<(Entity, &mut HullSectionHead)>,
    mut q_card: Query<(Entity, &mut HullRepairCard)>,
    mut q_salvage: Query<(Entity, &mut HullSalvageRows, &mut Node)>,
) {
    if !runtime.active {
        return;
    }
    let selected = runtime
        .selected
        .and_then(|sel| sections.collect().into_iter().find(|v| v.entity == sel));
    let head = match (&selected, runtime.selected_lost.as_deref()) {
        (Some(view), _) => Some(live_head(view)),
        (None, Some(lost)) if !sections.read_only() => site
            .resolve(StationServiceType::Rebuild)
            .and_then(|resolved| {
                let section = resolved.design.get(lost)?;
                let code = design_section_code(resolved.design, lost)?;
                Some(lost_head(code, section))
            }),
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
                .with_children(|parent| spawn_section_head(parent, head));
        }
        shown.0.clone_from(&head);
    }

    // `GameItems` is absent only before content loads, when there is no
    // plate to name and no removal to plan.
    let Some(items) = items.as_deref() else {
        return;
    };
    let stock = q_inventory
        .single()
        .map_or(0, |(inventory, jobs)| free_plates(inventory, jobs));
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
        let plate = items.design(&ItemDesignId::from(ItemRoleType::HullPlate));
        RepairCardView {
            code: view.code.clone(),
            family: SectionIconType::of(view.kind),
            plate: plate.name.clone(),
            category: plate.category,
            need,
            have: stock,
            secs: (PLATE_REPAIR_SECS * need as f32).round() as u32,
            from,
            to,
        }
    });
    for (entity, mut shown) in &mut q_card {
        if shown.0 == card {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(card) = &card {
            let spec = repair_card_spec(card, &icons);
            commands.entity(entity).with_child(recipe_card(spec));
        }
        shown.0.clone_from(&card);
    }

    let salvage = match &runtime.delete_verdict {
        Some(Ok(parts)) => selected.as_ref().map(|view| SalvageShown::Parts {
            code: view.code.clone(),
            family: SectionIconType::of(view.kind),
            parts: parts
                .iter()
                .filter(|(_, count)| **count > 0)
                .map(|(item, count)| (item.clone(), *count))
                .collect(),
        }),
        Some(Err(refusal)) => refusal
            .hold
            .map(|(need_g, free_g)| SalvageShown::Hold { need_g, free_g }),
        None => None,
    };
    for (entity, mut drawn, mut node) in &mut q_salvage {
        if drawn.0 == salvage {
            continue;
        }
        // An empty rows node would still take the block's row gap above the
        // verb.
        node.display = if salvage.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        commands.entity(entity).despawn_children();
        commands
            .entity(entity)
            .with_children(|block| match &salvage {
                Some(SalvageShown::Parts {
                    code,
                    family,
                    parts,
                }) => {
                    block.spawn(recipe_card(RecipeSpec {
                        needs: vec![RecipeNeed::count(
                            code,
                            icons.section(*family),
                            family.color(),
                            1,
                        )],
                        // With nothing back the arrow reads no `+`. A space
                        // holds its line: an empty text measures no height.
                        over: if parts.is_empty() { " " } else { "+" }.to_string(),
                        under: String::new(),
                        progress: None,
                        out_label: None,
                        outs: parts
                            .iter()
                            .map(|(item, count)| {
                                let design = items.design(item);
                                RecipeOut::count(
                                    &design.name,
                                    icons.category(design.category),
                                    category_color(design.category),
                                    *count,
                                )
                            })
                            .collect(),
                    }));
                }
                Some(SalvageShown::Hold { need_g, free_g }) => {
                    spawn_kv(
                        block,
                        "Hold",
                        text(
                            format!("{} / {}", kg_text(*free_g), kg_text(*need_g)),
                            TextRole::Value,
                        ),
                    )
                    .insert(Short(true));
                }
                None => {}
            });
        drawn.0.clone_from(&salvage);
    }
}

/// The Repair card for `card`: the plates in, the seconds over the arrow,
/// the section's integrity from and to out, with its gain bar.
fn repair_card_spec(card: &RepairCardView, icons: &InterfaceIcons) -> RecipeSpec {
    RecipeSpec {
        needs: vec![RecipeNeed {
            name: card.plate.clone(),
            icon: icons.category(card.category),
            tone: category_color(card.category),
            need: card.need,
            tally: RecipeTallyType::Have(card.have),
            bought: None,
        }],
        over: format!("{} s", card.secs),
        under: String::new(),
        progress: None,
        out_label: Some("Gives"),
        outs: vec![RecipeOut {
            name: card.code.clone(),
            icon: icons.section(card.family),
            tone: card.family.color(),
            line: vec![
                (format!("{:.0}%", card.from * 100.0), true),
                (" to ".to_string(), false),
                (format!("{:.0}%", card.to * 100.0), true),
            ],
            gain: Some((card.from, (card.to - card.from).max(0.0))),
        }],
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
        assert_eq!(mass_text(cell.mass()), "1");
        let slab = SectionCollider::Cuboid {
            size: Vec3::new(3.0, 3.0, 1.0),
        };
        assert_eq!(mass_text(slab.mass()), "9");
        // A PDC mount: a 0.5-cell cube is 0.125 t.
        let mount = SectionCollider::Cuboid {
            size: Vec3::splat(0.5),
        };
        assert_eq!(mass_text(mount.mass()), "0.1");
    }
}
