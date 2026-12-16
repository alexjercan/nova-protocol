//! The Hull pane's block of the player view ([`crate::observe`]), read off
//! what the pane's systems last drew: the summary, the Section panel and its
//! gates, the badges on screen, the parts table and the In progress rows.
//!
//! A hull shown read-only (an Info of the Ships pane) reads as the pane
//! draws it: its codes and condition, no edit, and no entity.
//!
//! Touch this module when the Hull pane draws a new block or verb.

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_ui::prelude::{Amount, Selected, TimeBar, Tooltip, VerbGate};

use super::{
    app::{view_option_name, VIEW_OPTIONS},
    catalogue::{HullCatalogueDetail, HullCatalogueTable, HullJobRows},
    held::HullSelectionBlock,
    panel::{
        HullControlKeys, HullSectionHead, HullSectionJob, HullSectionJobBar, HullSummary,
        HULL_DELETE, HULL_REBIND, HULL_REPAIR,
    },
    queue::HullQueueRows,
    rebuild::HullRebuildCard,
    scene::{
        lost_badge_name, section_badge_name, HullBlip, HullLostBlip, HullLostBlock,
        HullPanelButton, HullPanelField, HullRepairQuantity, HullRuntime, HullViewType,
    },
    sections::HullSections,
};
use crate::observe::{
    HullCataloguePageView, HullPaneView, HullSectionsPageView, KeybindView, OptionView,
    RepairFormView, SectionBadgeView, SectionPanelView, VerbView,
};

/// The Hull pane as drawn; `None` while the pane is not live.
pub(crate) fn observe_hull(world: &mut World) -> Option<HullPaneView> {
    world.run_system_once(read_hull).ok().flatten()
}

/// The Section panel's drawn parts: the head, the job block and its bar,
/// the Keybind keys, the selection block, and the Rebuild card.
type PanelQueries<'w, 's> = (
    Query<'w, 's, &'static HullSectionHead>,
    Query<'w, 's, (&'static HullSectionJob, &'static Node)>,
    Query<'w, 's, &'static TimeBar, With<HullSectionJobBar>>,
    Query<'w, 's, &'static HullControlKeys>,
    Query<'w, 's, &'static Node, With<HullSelectionBlock>>,
    Query<'w, 's, &'static HullRebuildCard>,
);

/// The Section panel's blocks, its verbs and the Repair amount row.
type BlockQueries<'w, 's> = (
    Query<'w, 's, (&'static HullPanelField, &'static Node)>,
    Query<
        'w,
        's,
        (
            &'static HullPanelButton,
            &'static VerbGate,
            Option<&'static Tooltip>,
            Has<Selected>,
        ),
    >,
    Query<'w, 's, &'static Amount, With<HullRepairQuantity>>,
);

/// The live and lost badges and the lost blocks they ride on.
type BadgeQueries<'w, 's> = (
    Query<'w, 's, &'static Visibility, With<HullBlip>>,
    Query<'w, 's, &'static Visibility, With<HullLostBlip>>,
    Query<'w, 's, &'static HullLostBlock>,
);

/// The summary, the In progress rows of both views, and the parts table
/// and part detail.
type ListQueries<'w, 's> = (
    Query<'w, 's, &'static HullSummary>,
    Query<'w, 's, &'static HullQueueRows>,
    Query<'w, 's, &'static HullCatalogueTable>,
    Query<'w, 's, &'static HullCatalogueDetail>,
    Query<'w, 's, &'static HullJobRows>,
);

fn read_hull(
    runtime: Res<HullRuntime>,
    sections: HullSections,
    panel: PanelQueries,
    blocks: BlockQueries,
    badges: BadgeQueries,
    lists: ListQueries,
) -> Option<HullPaneView> {
    if !runtime.active {
        return None;
    }
    let (q_summary, q_queue, q_table, q_detail, q_jobs) = lists;
    let view = runtime.view();
    let switch = if runtime.refits {
        VIEW_OPTIONS
            .iter()
            .map(|(label, option)| OptionView {
                label: (*label).to_string(),
                button: view_option_name(label),
                selected: *option == view,
            })
            .collect()
    } else {
        Vec::new()
    };
    let (sections_page, catalogue) = match view {
        HullViewType::Sections => {
            let page = HullSectionsPageView {
                summary: q_summary.iter().find_map(HullSummary::observe),
                #[cfg(not(target_arch = "wasm32"))]
                distress: runtime
                    .rescue
                    .as_ref()
                    .map(super::rescue::RescueView::observe),
                #[cfg(target_arch = "wasm32")]
                distress: None,
                badges: shown_badges(&runtime, &sections, badges),
                section: picked_section(panel, blocks),
                queue: q_queue.iter().flat_map(HullQueueRows::observe).collect(),
            };
            (Some(page), None)
        }
        HullViewType::Catalogue => {
            let page =
                q_table
                    .iter()
                    .find_map(HullCatalogueTable::observe)
                    .map(|(filter, rows)| HullCataloguePageView {
                        filter,
                        rows,
                        detail: q_detail.iter().find_map(HullCatalogueDetail::observe),
                        queue: q_jobs.iter().flat_map(HullJobRows::observe).collect(),
                    });
            (None, page)
        }
    };
    Some(HullPaneView {
        view: match view {
            HullViewType::Sections => "sections",
            HullViewType::Catalogue => "catalogue",
        },
        switch,
        read_only: sections.read_only(),
        sections: sections_page,
        catalogue,
    })
}

/// The badges on screen: live by code, then lost by code. A badge the
/// projection hides (off the view, under the part in hand, or not placed
/// yet) is not on screen.
fn shown_badges(
    runtime: &HullRuntime,
    sections: &HullSections,
    (q_live, q_lost, q_blocks): BadgeQueries,
) -> Vec<SectionBadgeView> {
    let shown = |visibility: Result<&Visibility, _>| {
        visibility.is_ok_and(|visibility| *visibility != Visibility::Hidden)
    };
    let live = sections.collect().into_iter().filter_map(|view| {
        let badge = runtime.blips.get(&view.entity)?;
        shown(q_live.get(*badge)).then(|| SectionBadgeView {
            button: section_badge_name(&view.code),
            family: crate::icons::SectionIconType::of(view.kind).label(),
            status: view.status(),
            picked: runtime.selected == Some(view.entity),
            code: view.code,
        })
    });
    let mut lost: Vec<SectionBadgeView> = runtime
        .lost_blips
        .iter()
        .filter(|(_, badge)| shown(q_lost.get(**badge)))
        .filter_map(|(block, _)| q_blocks.get(*block).ok())
        .map(|block| SectionBadgeView {
            button: lost_badge_name(&block.code),
            code: block.code.clone(),
            family: block.family.label(),
            status: "lost",
            picked: runtime.selected_lost.as_deref() == Some(block.section.as_str()),
        })
        .collect();
    lost.sort_by(|a, b| a.code.cmp(&b.code));
    live.chain(lost).collect()
}

/// The Section panel as drawn: the head, then each block that shows with
/// its verb's gate and hover. `None` with no pick or while a part in hand
/// takes the panel.
fn picked_section(
    (q_head, q_job, q_bar, q_keys, q_selection, q_rebuild): PanelQueries,
    (q_fields, q_verbs, q_amount): BlockQueries,
) -> Option<SectionPanelView> {
    let drawn = |node: &Node| node.display != Display::None;
    if !q_selection.iter().any(drawn) {
        return None;
    }
    let mut panel = q_head.iter().find_map(HullSectionHead::observe)?;
    let shows = |want: HullPanelField| {
        q_fields
            .iter()
            .any(|(field, node)| *field == want && drawn(node))
    };
    let verb = |want: HullPanelButton, word: &'static str, name: &str| {
        q_verbs
            .iter()
            .find(|(button, ..)| **button == want)
            .and_then(|(_, gate, hint, lit)| {
                let hint = hint.map(|hint| hint.0.clone()).unwrap_or_default();
                VerbView::gated(word, name.to_string(), gate, hint).map(|verb| (verb, lit))
            })
    };
    panel.job = q_job
        .iter()
        .find(|(_, node)| drawn(node))
        .and_then(|(job, _)| job.observe(q_bar.iter().next().copied()));
    if shows(HullPanelField::Control) {
        let rebind = verb(HullPanelButton::Rebind, "Rebind", HULL_REBIND);
        panel.keybind = Some(KeybindView {
            keys: q_keys
                .iter()
                .find_map(HullControlKeys::keys)
                .unwrap_or_default(),
            armed: rebind.as_ref().is_some_and(|(_, lit)| *lit),
            rebind: rebind.map(|(verb, _)| verb),
        });
    }
    if shows(HullPanelField::RepairForm) {
        panel.repair = q_amount
            .iter()
            .next()
            .zip(verb(HullPanelButton::Repair, "Repair", HULL_REPAIR))
            .map(|(amount, (verb, _))| RepairFormView {
                quantity: amount.value,
                limit: amount.max,
                field: format!("{HULL_REPAIR}Field"),
                max: format!("{HULL_REPAIR}Max"),
                verb,
            });
    }
    if shows(HullPanelField::Rebuild) {
        panel.rebuild = q_rebuild.iter().find_map(HullRebuildCard::observe);
    }
    if shows(HullPanelField::Salvage) {
        panel.remove = verb(HullPanelButton::Delete, "Remove", HULL_DELETE).map(|(verb, _)| verb);
    }
    Some(panel)
}
