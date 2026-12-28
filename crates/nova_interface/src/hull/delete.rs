//! The Hull pane's Delete action: take a selected section off the player
//! hull for good at a Refit site, or take a picked lost section out of its
//! design anywhere.
//!
//! One rule, [`plan_hull_delete`], answers both the panel and the act: the
//! site must offer Refit, the section must not hold a dock, and
//! [`remove_build_fault`] must find no new fault. The parts the strip
//! rule gives back ([`plan_section_yield`] at the section's health share)
//! must fit in the hold. [`update_hull_delete_verdict`] runs it for the
//! selection every frame. In a [`SectionDeleteRefusal`], [`delete_gate`]
//! hides Remove away from a dock that refits and disables it for every other
//! cause, which only Remove's tooltip names. A refusal still carries the
//! parts the strip rule gives back ([`StripTarget::parts`]), so the panel
//! draws them. For a split while docked the Hull view outlines the sections
//! that would lose the dock ([`SectionDeleteRefusal::severed`]) in the Danger
//! colour. A station refitting itself has no single dock anchor and outlines
//! none.
//!
//! The `hull_delete` key and the enabled button raise a
//! [`SectionDeleteCommand`]; a refused key does nothing.
//! [`apply_hull_delete_commands`] plans it again: the parts go in the hold,
//! one `Stripped` report names the player ship as the hull, and the
//! [`SectionRemoveRequest`] takes the section off and re-clads the hull round
//! the hole.
//!
//! A picked lost section has the same Remove button, docked or not, and no
//! `hull_delete` key. It shows no parts card: nothing comes back, as the parts
//! left with the section when it was destroyed. [`lost_section_remove_refusal`]
//! answers both the button and the act; a run that hides Refit shows no
//! button. The button raises a [`LostSectionRemoveCommand`], and
//! [`apply_hull_lost_remove_commands`] plans it again, raises the
//! [`LostSectionRemoveRequest`] and clears the pick.
//!
//! Touch this module when changing what Delete gives back or refuses.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::VerbGate;

use super::{
    rebuild::{ResolvedSite, StationSite, StationSiteType},
    scene::HullRuntime,
};

/// A request to delete one live section of the player ship, raised by the
/// `hull_delete` key or the panel's Delete button.
#[derive(Message, Clone, Copy, Debug)]
pub struct SectionDeleteCommand {
    /// The live section, a child of the player ship's root.
    pub target: Entity,
}

/// A request to remove one lost design section of the player ship from its
/// design, raised by the panel's Remove button.
#[derive(Message, Clone, Debug)]
pub struct LostSectionRemoveCommand {
    /// The lost design section id.
    pub section: String,
}

/// Why a delete is refused, in check order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SectionDeleteRefusalType {
    /// The ship is not docked.
    NotDocked,
    /// The site is not a living station, or this run hides Refit.
    NoRefitSite,
    /// The section holds a dock.
    DockedPort,
    /// The ship left would fail a post-build check it passed before.
    Build(RefitBuildFaultType),
    /// The parts weigh more than the hold has room for.
    Hold(HullStripPauseType),
}

/// How a delete is refused: the gate Remove wears, the words of its
/// tooltip, the parts the delete would give back and, for a split, the
/// sections that would be cut off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionDeleteRefusal {
    /// The gate of the panel's Remove.
    pub(crate) gate: VerbGate,
    /// The cause, as Remove's tooltip names it; empty while the gate hides
    /// Remove.
    pub(crate) reason: String,
    /// The parts the strip rule gives back at the section's health share,
    /// as an allowed delete would.
    pub(crate) parts: BTreeMap<ItemDesignId, u32>,
    /// The live sections that would lose the dock (those not in the piece
    /// holding the docked port); empty unless the reason is a split while
    /// docked.
    pub(crate) severed: Vec<Entity>,
}

/// What a planned delete takes off and gives back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SectionDelete {
    /// The design section id.
    pub(crate) section: String,
    /// The parts the strip rule gives back.
    pub(crate) parts: BTreeMap<ItemDesignId, u32>,
}

impl ResolvedSite<'_> {
    /// Plan deleting live section `target` at health share `health_share`
    /// against the hold `own`; `None` when `target` is not a live section of
    /// this ship.
    pub(crate) fn plan_delete(
        &self,
        items: &GameItems,
        assembly: (&GameRecipes, &GameSalvageConsts),
        target: Entity,
        health_share: f32,
        own: &ShipInventory,
    ) -> Option<Result<SectionDelete, SectionDeleteRefusalType>> {
        let index = self.live.iter().position(|live| live.entity == target)?;
        let section = self.design.get(&self.live[index].id)?;
        Some(self.plan_delete_at(items, assembly, index, section, health_share, own))
    }

    /// [`lost_section_remove_refusal`] for lost design section `section` of
    /// this ship, with its pending SOS call `call` and the refusal `cancel`
    /// of its pending rebuild job's cancel ([`lost_remove_cancel_refusal`]).
    ///
    /// # Panics
    ///
    /// As [`lost_section_remove_refusal`].
    pub(crate) fn lost_remove_refusal(
        &self,
        call: Option<&ShipRescueCall>,
        cancel: Option<RebuildCancelRefusal>,
        section: &str,
    ) -> Option<LostSectionRemoveRefusalType> {
        let live: Vec<(&str, PlacedSectionLinkPoints<'_>, bool)> = self
            .live
            .iter()
            .map(|live| {
                (
                    live.id.as_str(),
                    PlacedSectionLinkPoints {
                        position: live.position,
                        rotation: live.rotation,
                        link_points: &live.link_points,
                    },
                    live.working,
                )
            })
            .collect();
        lost_section_remove_refusal(self.design, &live, call, cancel, section)
    }

    fn plan_delete_at(
        &self,
        items: &GameItems,
        assembly: (&GameRecipes, &GameSalvageConsts),
        index: usize,
        section: &DesignSection,
        health_share: f32,
        own: &ShipInventory,
    ) -> Result<SectionDelete, SectionDeleteRefusalType> {
        match self.partner {
            None => return Err(SectionDeleteRefusalType::NotDocked),
            Some((_, false, _)) => return Err(SectionDeleteRefusalType::NoRefitSite),
            Some((_, true, _)) => {}
        }
        let entity = self.live[index].entity;
        if self.port == Some(entity) || self.visitor_ports.contains(&entity) {
            return Err(SectionDeleteRefusalType::DockedPort);
        }
        if let Some(fault) = remove_build_fault(&self.placed(), index) {
            return Err(SectionDeleteRefusalType::Build(fault));
        }
        let target = strip_target(section, assembly, health_share);
        let parts =
            plan_section_yield(items, target, own).map_err(SectionDeleteRefusalType::Hold)?;
        Ok(SectionDelete {
            section: section.id.clone(),
            parts,
        })
    }
}

/// The gate of the panel's Remove for `refusal`. Away from a dock that
/// refits Remove has no place: hidden. Every other cause disables it.
pub(crate) fn delete_gate(refusal: &SectionDeleteRefusalType) -> VerbGate {
    match refusal {
        SectionDeleteRefusalType::NotDocked | SectionDeleteRefusalType::NoRefitSite => {
            VerbGate::Hidden
        }
        SectionDeleteRefusalType::DockedPort
        | SectionDeleteRefusalType::Build(_)
        | SectionDeleteRefusalType::Hold(_) => VerbGate::Disabled,
    }
}

/// The words of Remove's tooltip for what the hold cannot take: `need_g`
/// grams against `free_g` free.
fn hold_room_reason(free_g: u32, need_g: u64) -> String {
    format!(
        "Cargo: {} free / {}",
        kg_text(u64::from(free_g)),
        kg_text(need_g)
    )
}

/// The words of Remove's tooltip for a lost section that stays.
pub(crate) fn lost_remove_reason(refusal: LostSectionRemoveRefusalType) -> String {
    match refusal {
        LostSectionRemoveRefusalType::RescueCall => "SOS rebuilds it".to_string(),
        LostSectionRemoveRefusalType::HoldsMount => "Holds a lost mount".to_string(),
        LostSectionRemoveRefusalType::LastThruster => "Last thruster".to_string(),
        LostSectionRemoveRefusalType::LastController => "Last controller".to_string(),
        LostSectionRemoveRefusalType::LastDockingPort => "Last docking port".to_string(),
        LostSectionRemoveRefusalType::RebuildRefund { free_g, need_g } => {
            hold_room_reason(free_g, need_g)
        }
    }
}

/// The refusal of the cancel a removal of lost section `section` runs first,
/// of its pending rebuild job on a ship with `jobs`, `hold` and `queue`
/// ([`plan_rebuild_cancel`]); `None` with no such job or a cancel that goes.
///
/// # Panics
///
/// With a pending rebuild job and no item catalog: a rebuild job starts
/// only after it loads.
pub(crate) fn lost_remove_cancel_refusal(
    section: &str,
    jobs: Option<&ShipRepairJobs>,
    hold: &ShipInventory,
    queue: Option<&ShipCraftQueue>,
    items: Option<&GameItems>,
) -> Option<RebuildCancelRefusal> {
    let jobs = jobs.filter(|jobs| {
        jobs.0
            .iter()
            .any(|job| job.section == section && matches!(job.work, RepairWorkType::Rebuild { .. }))
    })?;
    let items = items.expect("a rebuild job starts after the item catalog loads");
    plan_rebuild_cancel(jobs, section, hold, queue, items).err()
}

/// The one word for an add that would leave the ship with the post-build
/// `fault`.
pub(crate) fn build_fault_tag(fault: &RefitBuildFaultType) -> &'static str {
    match fault {
        RefitBuildFaultType::Disconnected { .. } => "SPLITS",
        RefitBuildFaultType::InvalidSockets => "SOCKETS",
        RefitBuildFaultType::BlockedExit => "LANE",
        RefitBuildFaultType::Underpowered { .. } => "THRUST",
        RefitBuildFaultType::Undercontrolled { .. } => "CTL COUNT",
    }
}

/// The live sections that would float off the dock once `live[index]` came
/// off and the ship fell into `pieces` (indices into the after-list): every
/// piece but the one holding the docked port. None at the hull's own site,
/// which has no single dock anchor.
///
/// # Panics
///
/// On fewer than two pieces, a piece index outside the live list, a section
/// in two pieces, a port in no piece, or no port away from the hull's own
/// site: the graph rule and the dock disagree, which is a rule bug, not a
/// runtime condition.
fn severed_sections(
    resolved: &ResolvedSite<'_>,
    index: usize,
    pieces: &[Vec<usize>],
) -> Vec<Entity> {
    assert!(
        pieces.len() >= 2,
        "delete: a split fault names {} piece(s)",
        pieces.len()
    );
    let live_index = |after: usize| if after < index { after } else { after + 1 };
    let mut seen = vec![false; resolved.live.len()];
    let mut kept = None;
    for (piece_index, piece) in pieces.iter().enumerate() {
        for &after in piece {
            let at = live_index(after);
            let Some(section) = resolved.live.get(at) else {
                panic!(
                    "delete: piece index {after} is outside the {} live sections",
                    resolved.live.len()
                );
            };
            assert!(
                !std::mem::replace(&mut seen[at], true),
                "delete: live section {} is in two pieces",
                section.id
            );
            if Some(section.entity) == resolved.port {
                kept = Some(piece_index);
            }
        }
    }
    let Some(port) = resolved.port else {
        assert!(
            resolved.own_site(),
            "delete: a split is planned with no docked port away from the hull's own site"
        );
        return Vec::new();
    };
    let kept = kept
        .unwrap_or_else(|| panic!("delete: the port {port:?} the dock holds by is in no piece"));
    pieces
        .iter()
        .enumerate()
        .filter(|(piece_index, _)| *piece_index != kept)
        .flat_map(|(_, piece)| {
            piece
                .iter()
                .map(|&after| resolved.live[live_index(after)].entity)
        })
        .collect()
}

/// The health share a delete gives parts back at: current over max, or
/// whole for a section with no pool.
fn health_share(health: Option<&Health>) -> f32 {
    match health {
        Some(health) if health.max > 0.0 => (health.current / health.max).clamp(0.0, 1.0),
        _ => 1.0,
    }
}

/// The parts a delete gives back, one line per part in id order: `+1 Frame`,
/// `+3 Panel`. Empty when it gives nothing back.
pub fn delete_yield_lines(items: &GameItems, parts: &BTreeMap<ItemDesignId, u32>) -> Vec<String> {
    parts
        .iter()
        .filter(|(_, count)| **count > 0)
        .map(|(item, count)| format!("+{count} {}", items.design(item).name))
        .collect()
}

fn strip_target<'a>(
    section: &'a DesignSection,
    (recipes, salvage): (&'a GameRecipes, &GameSalvageConsts),
    health_share: f32,
) -> StripTarget<'a> {
    let base = &section.config.base;
    StripTarget {
        inputs: recipes
            .section_recipe(&base.id)
            .map_or(&[][..], |recipe| recipe.inputs.as_slice()),
        strip_yield: base
            .strip_yield
            .unwrap_or(salvage.0.default_strip_yield as f32),
        strip_keep: base.strip_keep.as_ref(),
        health_share,
    }
}

/// What deleting live section `target` would do now: its design code and
/// the planned delete, or the [`SectionDeleteRefusal`]. `None` when `target`
/// is not a live section of this ship. The one rule the panel's Remove button
/// and [`apply_hull_delete_commands`] both read.
pub(crate) fn plan_hull_delete(
    resolved: &ResolvedSite<'_>,
    items: &GameItems,
    assembly: (&GameRecipes, &GameSalvageConsts),
    target: Entity,
    health: Option<&Health>,
    own: &ShipInventory,
) -> Option<(String, Result<SectionDelete, SectionDeleteRefusal>)> {
    let share = health_share(health);
    let planned = resolved.plan_delete(items, assembly, target, share, own)?;
    let index = resolved
        .live
        .iter()
        .position(|live| live.entity == target)?;
    let section = resolved.design.get(&resolved.live[index].id)?;
    let code = resolved.codes().get(&section.id)?.to_string();
    let planned = planned.map_err(|refusal| {
        let severed = match &refusal {
            SectionDeleteRefusalType::Build(RefitBuildFaultType::Disconnected { pieces }) => {
                severed_sections(resolved, index, pieces)
            }
            _ => Vec::new(),
        };
        let reason = match &refusal {
            SectionDeleteRefusalType::NotDocked | SectionDeleteRefusalType::NoRefitSite => {
                String::new()
            }
            SectionDeleteRefusalType::DockedPort => "Docked port".to_string(),
            SectionDeleteRefusalType::Build(fault) => match fault {
                RefitBuildFaultType::Disconnected { .. } => "Splits ship",
                RefitBuildFaultType::InvalidSockets => "Sockets",
                other => unreachable!("Remove must only check sockets, got {other:?}"),
            }
            .to_string(),
            SectionDeleteRefusalType::Hold(HullStripPauseType::HoldFull { need_g, free_g }) => {
                hold_room_reason(*free_g, *need_g)
            }
        };
        let target = strip_target(section, assembly, share);
        SectionDeleteRefusal {
            gate: delete_gate(&refusal),
            reason,
            parts: target.parts(),
            severed,
        }
    });
    Some((code, planned))
}

/// Raise a [`SectionDeleteCommand`] for a live selection when the panel's
/// Delete button is clicked while the delete holds, or a
/// [`LostSectionRemoveCommand`] for a picked lost section, which the apply
/// plans. A refused delete disables or hides the button, so the verdict check
/// is the backstop for a click in the same frame the verdict turned.
pub(crate) fn on_hull_delete_button(
    _activate: On<Activate>,
    runtime: Res<HullRuntime>,
    mut deletes: MessageWriter<SectionDeleteCommand>,
    mut removals: MessageWriter<LostSectionRemoveCommand>,
) {
    if let Some(target) = runtime.selected {
        if matches!(runtime.delete_verdict(), Some(Ok(_))) {
            deletes.write(SectionDeleteCommand { target });
        }
    } else if let Some(section) = runtime.selected_lost.clone() {
        removals.write(LostSectionRemoveCommand { section });
    }
}

/// Cache [`plan_hull_delete`] for the selection, for the panel's Remove
/// block, the Hull view's severed blocks, the `hull_delete` key and
/// [`HullRuntime::delete_verdict`]: the parts, or the refusal. `None` while
/// there is no selection, a part is in hand or the pane is closed: the block
/// hides and the key does nothing.
pub(crate) fn update_hull_delete_verdict(
    mut runtime: ResMut<HullRuntime>,
    held: Res<HeldPart>,
    items: Option<Res<GameItems>>,
    assembly: (Option<Res<GameRecipes>>, Option<Res<GameSalvageConsts>>),
    site: StationSite,
    q_health: Query<&Health, With<SectionMarker>>,
    q_hold: Query<&ShipInventory, With<PlayerSpaceshipMarker>>,
) {
    let verdict = (|| {
        let target = runtime.selected?;
        if !runtime.active || held.0.is_some() {
            return None;
        }
        let resolved = site.resolve(StationSiteType::Refit)?;
        let items = items.as_deref()?;
        let own = q_hold.get(resolved.player).ok()?;
        let (_, planned) = plan_hull_delete(
            &resolved,
            items,
            (assembly.0.as_deref()?, assembly.1.as_deref()?),
            target,
            q_health.get(target).ok(),
            own,
        )?;
        Some(planned.map(|delete| delete.parts))
    })();
    if runtime.delete_verdict != verdict {
        runtime.delete_verdict = verdict;
    }
}

/// Apply [`SectionDeleteCommand`]s by [`plan_hull_delete`]: put the parts in
/// the hold, queue one `Stripped` report with the player ship as the hull,
/// raise the [`SectionRemoveRequest`] and clear the selection; the hold and
/// the view show the result. A refused command changes nothing: the key and
/// the button refuse before they raise one. A command for a section no
/// longer live is dropped.
///
/// # Panics
///
/// On a player ship with no scenario id: every scenario ship wears one.
pub(crate) fn apply_hull_delete_commands(
    mut messages: MessageReader<SectionDeleteCommand>,
    mut runtime: ResMut<HullRuntime>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    assembly: (Option<Res<GameRecipes>>, Option<Res<GameSalvageConsts>>),
    site: StationSite,
    q_health: Query<&Health, With<SectionMarker>>,
    mut q_player: Query<
        (&EntityId, &mut ShipInventory, &mut ShipInventoryReports),
        With<PlayerSpaceshipMarker>,
    >,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items), Some(recipes), Some(salvage)) = (
        site.resolve(StationSiteType::Refit),
        items,
        assembly.0,
        assembly.1,
    ) else {
        messages.clear();
        return;
    };
    // One delete a frame: the site was read before it, and the section it
    // took stays live until the commands run.
    let mut deleted = false;
    for command in messages.read() {
        if deleted {
            continue;
        }
        let Ok((hull, mut own, mut reports)) = q_player.get_mut(resolved.player) else {
            panic!(
                "delete: the player ship {:?} carries no scenario id or hold",
                resolved.player
            );
        };
        let Some((code, Ok(delete))) = plan_hull_delete(
            &resolved,
            &items,
            (&recipes, &salvage),
            command.target,
            q_health.get(command.target).ok(),
            &own,
        ) else {
            continue;
        };
        for (item, &count) in &delete.parts {
            own.add(&items, item, count);
        }
        let lines = delete_yield_lines(&items, &delete.parts);
        info!(
            "delete: {code} ('{}') gave {}",
            delete.section,
            if lines.is_empty() {
                "nothing to salvage".to_string()
            } else {
                lines.join(", ")
            }
        );
        reports.0.push(ShipInventoryReport::Stripped {
            hull: hull.0.clone(),
            section: code.clone(),
            parts: delete.parts,
        });
        commands.trigger(SectionRemoveRequest {
            entity: resolved.player,
            section: command.target,
        });
        if runtime.selected == Some(command.target) {
            runtime.selected = None;
        }
        deleted = true;
    }
}

/// Apply [`LostSectionRemoveCommand`]s by [`lost_section_remove_refusal`],
/// planned again now with the cancel of the section's pending rebuild job
/// ([`lost_remove_cancel_refusal`]): log the removal, raise the
/// [`LostSectionRemoveRequest`], which cancels that job and drops the
/// section in one step, and clear the pick. No report is queued. A refused
/// command changes nothing, and Remove then shows the refusal, as does one
/// for a section no longer lost or no longer in the design (a rebuild or an
/// earlier command got there first), or one in a run that hides Refit.
#[expect(
    clippy::type_complexity,
    reason = "the player ship's call, jobs, hold and queue in one query"
)]
pub(crate) fn apply_hull_lost_remove_commands(
    mut messages: MessageReader<LostSectionRemoveCommand>,
    mut runtime: ResMut<HullRuntime>,
    mut commands: Commands,
    site: StationSite,
    items: Option<Res<GameItems>>,
    q_player: Query<
        (
            Option<&ShipRescueCall>,
            Option<&ShipRepairJobs>,
            Option<&ShipInventory>,
            Option<&ShipCraftQueue>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
) {
    if messages.is_empty() {
        return;
    }
    let Some(resolved) = site
        .resolve(StationSiteType::Refit)
        .filter(|_| site.refit_shown())
    else {
        messages.clear();
        return;
    };
    let (call, jobs, hold, queue) = q_player.get(resolved.player).unwrap_or_default();
    // One removal a frame: the design names the section until the commands
    // run, and the next one must be planned without it.
    let mut removed = false;
    for command in messages.read() {
        let section = command.section.as_str();
        if removed || !resolved.lost().any(|lost| lost.id == section) {
            continue;
        }
        let cancel = hold.and_then(|hold| {
            lost_remove_cancel_refusal(section, jobs, hold, queue, items.as_deref())
        });
        if let Some(refusal) = resolved.lost_remove_refusal(call, cancel, section) {
            info!("lost remove: '{section}' stays: {refusal:?}");
            continue;
        }
        let codes = resolved.codes();
        let code = codes.get(section).expect("a design section has a code");
        info!("lost remove: {code} ('{section}') leaves the design");
        commands.trigger(LostSectionRemoveRequest {
            entity: resolved.player,
            section: section.to_string(),
        });
        if runtime.selected_lost.as_deref() == Some(section) {
            runtime.selected_lost = None;
        }
        removed = true;
    }
}
