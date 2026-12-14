//! The Hull pane's Delete action: take a selected section off the player
//! ship for good while it is docked at a station that refits, or take a
//! picked lost section out of its design anywhere.
//!
//! One rule, [`plan_hull_delete`], answers both the panel and the act: the
//! dock must offer Refit, the section must not be the port the dock holds
//! by, [`remove_build_fault`] must find no new fault, and the parts the strip
//! rule gives back ([`plan_section_yield`] at the section's health share)
//! must fit in the hold. [`update_hull_delete_verdict`] runs it for the
//! selection every frame. In a [`SectionDeleteRefusal`], [`delete_gate`]
//! hides Remove away from a dock that refits and disables it for every other
//! cause, which only Remove's tooltip names. A refusal still carries the
//! parts the strip rule gives back ([`StripTarget::parts`]), so the panel
//! draws them. For a split while docked the Hull view outlines the sections
//! that would lose the dock ([`SectionDeleteRefusal::severed`]) in the Danger
//! colour; a station refitting itself holds by no dock and outlines none.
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
    /// The section is the port the dock holds by.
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
        if self.port == Some(self.live[index].entity) {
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
/// With a pending rebuild job and no item or recipe catalog: a rebuild job
/// starts only after both load.
pub(crate) fn lost_remove_cancel_refusal(
    section: &str,
    jobs: Option<&ShipRepairJobs>,
    hold: &ShipInventory,
    queue: Option<&ShipCraftQueue>,
    items: Option<&GameItems>,
    recipes: Option<&GameRecipes>,
) -> Option<RebuildCancelRefusal> {
    let jobs = jobs.filter(|jobs| {
        jobs.0
            .iter()
            .any(|job| job.section == section && matches!(job.work, RepairWorkType::Rebuild { .. }))
    })?;
    let items = items.expect("a rebuild job starts after the item catalog loads");
    let recipes = recipes.expect("a rebuild job starts after the recipe catalog loads");
    plan_rebuild_cancel(jobs, section, hold, queue, items, recipes).err()
}

/// The one word for an add that would leave the ship with the post-build
/// `fault`.
pub(crate) fn build_fault_tag(fault: &RefitBuildFaultType) -> &'static str {
    match fault {
        RefitBuildFaultType::Disconnected { .. } => "SPLITS",
        RefitBuildFaultType::InvalidSockets => "SOCKETS",
        RefitBuildFaultType::BlockedExit => "LANE",
        RefitBuildFaultType::Underpowered { .. } => "THRUST",
        RefitBuildFaultType::NoController => "NO CONTROLLER",
        RefitBuildFaultType::LastWeapon => "NO WPN",
        RefitBuildFaultType::Undercontrolled { .. } => "CTL COUNT",
    }
}

/// The live sections that would float off the dock once `live[index]` came
/// off and the ship fell into `pieces` (indices into the after-list): every
/// piece but the one holding the docked port. None at the hull's own site,
/// which holds by no dock, so no piece stays anchored.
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
                RefitBuildFaultType::BlockedExit => "Blocked lane",
                RefitBuildFaultType::Underpowered { .. } => "Thrust too low",
                RefitBuildFaultType::NoController => "Last controller",
                RefitBuildFaultType::LastWeapon => "Last weapon",
                RefitBuildFaultType::Undercontrolled { .. } => "Too few controllers",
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
    (items, recipes): (Option<Res<GameItems>>, Option<Res<GameRecipes>>),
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
            lost_remove_cancel_refusal(
                section,
                jobs,
                hold,
                queue,
                items.as_deref(),
                recipes.as_deref(),
            )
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

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_events::prelude::{GeneratedBodyId, Meters3, SectorCoord};
    use nova_gameplay::test_support::test_items;
    use nova_input::prelude::{InputBindings, InputSource};
    use nova_scenario::prelude::*;
    use nova_ui::prelude::Tooltip;

    use super::*;
    use crate::{
        hull::{
            panel::update_hull_panel,
            queue::{update_hull_queue, HullQueueRows},
            scene::HullPanelButton,
            sections::{assign_section_codes, HullViewSubject, SectionCode},
        },
        icons::InterfaceIcons,
    };

    /// The sections `SectionRemoveRequest` asked to take off.
    #[derive(Resource, Default)]
    struct Removed(Vec<Entity>);

    fn cube_points() -> Vec<LinkPoint> {
        [
            ("px", Vec3::X),
            ("nx", Vec3::NEG_X),
            ("py", Vec3::Y),
            ("ny", Vec3::NEG_Y),
            ("pz", Vec3::Z),
            ("nz", Vec3::NEG_Z),
        ]
        .into_iter()
        .map(|(id, normal)| LinkPoint {
            id: id.to_string(),
            position: normal * 0.5,
            normal,
        })
        .collect()
    }

    /// The player ship: a hull with its docking port above, its computer
    /// below, its drive aft and a gun forward, each a one-cell cube.
    struct Ship {
        player: Entity,
        port: Entity,
        hull: Entity,
        computer: Entity,
        drive: Entity,
        gun: Entity,
        /// A second gun on the hull's fore face, so one gun may come off.
        gun_b: Entity,
    }

    /// The delete app with the player ship holding `capacity_g`, docked port
    /// to port with a living station.
    fn docked_app(capacity_g: u32) -> (App, Ship) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<GameResearchTree>();
        app.init_resource::<PlayerResearch>();
        let items = test_items();
        app.insert_resource(items.clone());
        app.insert_resource(HullRuntime {
            active: true,
            ..default()
        });
        app.init_resource::<HeldPart>();
        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        app.init_resource::<Removed>();
        app.add_message::<SectionDeleteCommand>();
        app.add_observer(
            |request: On<SectionRemoveRequest>, mut removed: ResMut<Removed>| {
                removed.0.push(request.section);
            },
        );
        app.add_systems(
            Update,
            (apply_hull_delete_commands, update_hull_delete_verdict).chain(),
        );
        use nova_gameplay::test_support::test_section_recipe;
        let mut recipes = Vec::new();
        let mut design =
            |id: &str, kind: SectionKind, position: Vec3, circuits: u32, mechanisms: u32| {
                let mut inputs = vec![("base/Circuit", circuits)];
                if mechanisms != 0 {
                    inputs.push(("base/Mechanism", mechanisms));
                }
                recipes.push(test_section_recipe(id, &inputs));
                DesignSection {
                    id: id.to_string(),
                    position,
                    rotation: Quat::IDENTITY,
                    config: SectionConfig {
                        base: BaseSectionConfig {
                            id: id.to_string(),
                            name: id.to_string(),
                            collider: Some(SectionCollider::Cuboid { size: Vec3::ONE }),
                            link_points: cube_points(),
                            ..default()
                        },
                        kind,
                    },
                }
            };
        let sections = vec![
            design(
                "hull",
                SectionKind::Hull(HullSectionConfig::default()),
                Vec3::ZERO,
                2,
                0,
            ),
            design(
                "port",
                SectionKind::Docking(DockingSectionConfig::default()),
                Vec3::Y,
                2,
                0,
            ),
            design(
                "computer",
                SectionKind::Controller(ControllerSectionConfig {
                    steering_lag: 0.2,
                    max_torque: 1.0,
                    render_mesh: None,
                    render_mesh_transform: None,
                }),
                Vec3::NEG_Y,
                2,
                0,
            ),
            design(
                "drive",
                SectionKind::Thruster(ThrusterSectionConfig {
                    magnitude: 1000.0,
                    ..default()
                }),
                Vec3::NEG_X,
                2,
                0,
            ),
            design(
                "gun",
                SectionKind::Turret(TurretSectionConfig::default()),
                Vec3::X,
                6,
                2,
            ),
            design(
                "gun_b",
                SectionKind::Turret(TurretSectionConfig::default()),
                Vec3::Z,
                6,
                2,
            ),
        ];
        let world = app.world_mut();
        world.insert_resource(GameRecipes::new(recipes));
        world.init_resource::<GameSalvageConsts>();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId("player".to_string()),
                ShipInventory::new(&items, capacity_g, []),
                ShipInventoryReports::default(),
                ShipDesignSections(sections.clone()),
            ))
            .id();
        let live: Vec<Entity> = sections
            .iter()
            .map(|section| {
                world
                    .spawn((
                        SectionMarker,
                        EntityId(section.id.clone()),
                        Transform::from_translation(section.position),
                        SectionLinkPoints(cube_points()),
                        Health::new(100.0),
                        ChildOf(player),
                    ))
                    .id()
            })
            .collect();
        let station = world
            .spawn((
                SpaceshipRootMarker,
                StationMarker,
                StationAdvancement(0.0),
                StationBuilds(
                    sections
                        .iter()
                        .map(|section| section.config.base.id.clone())
                        .collect(),
                ),
            ))
            .id();
        let station_port = world.spawn(ChildOf(station)).id();
        let connection = world
            .spawn(DockingConnection {
                first_ship: player,
                first_section: live[1],
                second_ship: station,
                second_section: station_port,
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        world.entity_mut(player).insert(DockedShip {
            connection,
            helm: Quat::IDENTITY,
            drives: false,
        });
        app.update();
        (
            app,
            Ship {
                player,
                hull: live[0],
                port: live[1],
                computer: live[2],
                drive: live[3],
                gun: live[4],
                gun_b: live[5],
            },
        )
    }

    fn delete(app: &mut App, target: Entity) {
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(target);
        app.world_mut()
            .write_message(SectionDeleteCommand { target });
        app.update();
    }

    /// The cached verdict for `target` once it is selected.
    fn verdict(
        app: &mut App,
        target: Entity,
    ) -> Option<Result<BTreeMap<ItemDesignId, u32>, VerbGate>> {
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(target);
        app.update();
        app.world()
            .resource::<HullRuntime>()
            .delete_verdict()
            .map(|verdict| verdict.cloned().map_err(VerbGate::clone))
    }

    /// The cached refusal of `target` once it is selected.
    fn refusal(app: &mut App, target: Entity) -> SectionDeleteRefusal {
        verdict(app, target);
        match &app.world().resource::<HullRuntime>().delete_verdict {
            Some(Err(refusal)) => refusal.clone(),
            other => panic!("the delete is not refused: {other:?}"),
        }
    }

    /// The sections the cached verdict says would lose the dock, sorted.
    fn severed(app: &App) -> Vec<Entity> {
        let mut severed = app
            .world()
            .resource::<HullRuntime>()
            .delete_severed()
            .to_vec();
        severed.sort();
        severed
    }

    fn reports(app: &App, player: Entity) -> &[ShipInventoryReport] {
        &app.world()
            .get::<ShipInventoryReports>(player)
            .expect("the player keeps reports")
            .0
    }

    /// A part in hand takes Delete away: no verdict, so the button hides and
    /// the key and the button do nothing. An empty hand gives it back.
    #[test]
    fn a_part_in_hand_takes_delete_away() {
        let (mut app, ship) = docked_app(1_000_000);
        app.insert_resource(HeldPart(Some("pdc".to_string())));
        assert_eq!(verdict(&mut app, ship.gun), None);
        app.insert_resource(HeldPart(None));
        assert!(matches!(verdict(&mut app, ship.gun), Some(Ok(_))));
    }

    /// A docked delete of a leaf gun names its strip yield before the press,
    /// puts it in the hold, reports it as stripped off the player's own hull,
    /// asks for its removal and clears the selection.
    #[test]
    fn a_deleted_section_puts_its_strip_yield_in_the_hold_and_reports_it_stripped() {
        let (mut app, ship) = docked_app(1_000_000);
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(ship.gun);
        app.update();
        assert_eq!(
            app.world().resource::<HullRuntime>().delete_verdict(),
            Some(Ok(&BTreeMap::from([
                ("base/Mechanism".into(), 1),
                ("base/Circuit".into(), 3)
            ])))
        );
        assert!(delete_yield_lines(&test_items(), &BTreeMap::new()).is_empty());

        delete(&mut app, ship.gun);
        let hold = app.world().get::<ShipInventory>(ship.player).unwrap();
        assert_eq!(hold.count(&"base/Circuit".into()), 3);
        assert_eq!(hold.count(&"base/Mechanism".into()), 1);
        let stripped: Vec<(&str, &str)> = reports(&app, ship.player)
            .iter()
            .filter_map(|report| match report {
                ShipInventoryReport::Stripped { hull, section, .. } => {
                    Some((hull.as_str(), section.as_str()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(stripped, [("player", "PDC-1")]);
        assert_eq!(app.world().resource::<Removed>().0, [ship.gun]);
        assert_eq!(app.world().resource::<HullRuntime>().selected(), None);
    }

    /// A docked port, a last weapon and a full hold each refuse a delete that
    /// still carries the parts an allowed delete of the same section gives at
    /// the same health.
    #[test]
    fn a_refused_delete_carries_the_parts_an_allowed_one_gives_at_the_same_health() {
        let (mut app, ship) = docked_app(1_000_000);
        let damage = |app: &mut App, section: Entity| {
            app.world_mut().get_mut::<Health>(section).unwrap().current = 70.0;
        };
        damage(&mut app, ship.gun);
        let gun = BTreeMap::from([("base/Circuit".into(), 2)]);
        assert_eq!(
            verdict(&mut app, ship.gun),
            Some(Ok(gun.clone())),
            "7 tenths of a 6 circuit gun at a half yield"
        );

        app.world_mut()
            .entity_mut(ship.gun_b)
            .insert(SectionInactiveMarker);
        let last = refusal(&mut app, ship.gun);
        assert_eq!((last.reason.as_str(), &last.parts), ("Last weapon", &gun));

        // 20 kg of circuits, with room for 15.
        let (mut small, small_ship) = docked_app(15_000);
        damage(&mut small, small_ship.gun);
        let full = refusal(&mut small, small_ship.gun);
        assert_eq!(
            (full.reason.as_str(), &full.parts),
            ("Cargo: 15 kg free / 20 kg", &gun)
        );

        // The port comes off while the dock holds by another section.
        let connection = app
            .world()
            .get::<DockedShip>(ship.player)
            .unwrap()
            .connection;
        let hold_by = |app: &mut App, section: Entity| {
            app.world_mut()
                .get_mut::<DockingConnection>(connection)
                .unwrap()
                .first_section = section;
        };
        hold_by(&mut app, ship.gun_b);
        let port = BTreeMap::from([("base/Circuit".into(), 1)]);
        assert_eq!(verdict(&mut app, ship.port), Some(Ok(port.clone())));
        hold_by(&mut app, ship.port);
        let held = refusal(&mut app, ship.port);
        assert_eq!((held.reason.as_str(), &held.parts), ("Docked port", &port));
    }

    /// A delete that would split the ship, take its last working computer,
    /// its last working weapon or its last working drive, let go of the
    /// dock or overfill the hold is refused before any press: disabled with
    /// its cause as the tooltip words. A split names every section off the port's piece as
    /// severed. A command raised for it anyway changes nothing. A dead gun
    /// comes off while a working one stays.
    #[test]
    fn a_delete_is_refused_by_its_gate_and_changes_nothing() {
        let (mut app, ship) = docked_app(1_000_000);
        let refused = |app: &mut App, target: Entity| {
            let refusal = refusal(app, target);
            assert_eq!(refusal.gate, VerbGate::Disabled);
            refusal.reason
        };
        assert_eq!(refused(&mut app, ship.hull), "Splits ship");
        // The hull joins everything: without it the port's piece is the port
        // alone, and the computer, the drive and the guns lose the dock.
        let mut cut = vec![ship.computer, ship.drive, ship.gun, ship.gun_b];
        cut.sort();
        assert_eq!(severed(&app), cut);
        assert_eq!(refused(&mut app, ship.computer), "Last controller");
        assert!(
            severed(&app).is_empty(),
            "only a split names severed sections"
        );
        assert_eq!(refused(&mut app, ship.drive), "Thrust too low");
        assert!(matches!(verdict(&mut app, ship.gun), Some(Ok(_))));
        app.world_mut()
            .entity_mut(ship.gun_b)
            .insert(SectionInactiveMarker);
        assert_eq!(
            refused(&mut app, ship.gun),
            "Last weapon",
            "a dead gun leaves the working one the last"
        );
        assert!(
            matches!(verdict(&mut app, ship.gun_b), Some(Ok(_))),
            "a dead gun comes off"
        );
        assert_eq!(refused(&mut app, ship.port), "Docked port");
        assert!(severed(&app).is_empty());
        delete(&mut app, ship.port);
        assert_eq!(
            app.world().resource::<HullRuntime>().selected(),
            Some(ship.port),
            "a refusal leaves its section selected"
        );

        // 30 kg of circuits and 40 kg of mechanism, with room for 50.
        let (mut small, small_ship) = docked_app(50_000);
        assert_eq!(
            refused(&mut small, small_ship.gun),
            "Cargo: 50 kg free / 70 kg"
        );
        delete(&mut small, small_ship.gun);

        for (app, player) in [(&app, ship.player), (&small, small_ship.player)] {
            assert!(reports(app, player).is_empty());
            assert!(app.world().resource::<Removed>().0.is_empty());
            assert!(
                app.world()
                    .get::<ShipInventory>(player)
                    .unwrap()
                    .count(&"base/Circuit".into())
                    == 0
            );
        }
    }

    /// An owned station refitting itself holds by no dock, so a split leaves
    /// no piece to keep: Remove is disabled as a split and no section is
    /// outlined as severed.
    #[test]
    fn a_split_of_an_owned_station_refitting_itself_is_refused_with_nothing_severed() {
        let (mut app, ship) = docked_app(1_000_000);
        let world = app.world_mut();
        world
            .entity_mut(ship.player)
            .remove::<DockedShip>()
            .insert((
                StationMarker,
                OwnedStationMarker,
                StationBuilds(Vec::new()),
                StationAdvancement(0.0),
            ));
        let refusal = refusal(&mut app, ship.hull);
        assert_eq!(
            (refusal.gate, refusal.reason.as_str()),
            (VerbGate::Disabled, "Splits ship")
        );
        assert!(severed(&app).is_empty());
        delete(&mut app, ship.hull);
        assert!(app.world().resource::<Removed>().0.is_empty());
        assert!(reports(&app, ship.player).is_empty());
    }

    /// One one-cell section of a lost-removal ship, with 100 health.
    fn part(id: &str, kind: SectionKind, position: Vec3) -> SpaceshipSectionConfig {
        SpaceshipSectionConfig {
            id: id.to_string(),
            position,
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    name: id.to_string(),
                    health: 100.0,
                    link_points: cube_points(),
                    ..default()
                },
                kind,
            }),
        }
    }

    fn plate(id: &str, position: Vec3) -> SpaceshipSectionConfig {
        part(
            id,
            SectionKind::Hull(HullSectionConfig::default()),
            position,
        )
    }

    fn computer(id: &str, position: Vec3) -> SpaceshipSectionConfig {
        let config = ControllerSectionConfig {
            steering_lag: 0.2,
            max_torque: 1.0,
            render_mesh: None,
            render_mesh_transform: None,
        };
        part(id, SectionKind::Controller(config), position)
    }

    fn drive(id: &str, position: Vec3) -> SpaceshipSectionConfig {
        let config = ThrusterSectionConfig {
            magnitude: 1000.0,
            ..default()
        };
        part(id, SectionKind::Thruster(config), position)
    }

    fn dock(id: &str, position: Vec3) -> SpaceshipSectionConfig {
        part(
            id,
            SectionKind::Docking(DockingSectionConfig::default()),
            position,
        )
    }

    /// The undocked player ship built from `sections` with `input_mapping`,
    /// then `lost` destroyed, under the real spaceship observers and the lost
    /// remove apply.
    fn lost_app(
        sections: Vec<SpaceshipSectionConfig>,
        input_mapping: BTreeMap<String, Vec<InputSource>>,
        lost: &[&str],
    ) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SpaceshipPlugin));
        app.insert_resource(test_items());
        app.insert_resource(nova_gameplay::test_support::test_hull_repairs());
        app.insert_resource(HullRuntime {
            active: true,
            ..default()
        });
        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        app.add_message::<LostSectionRemoveCommand>();
        app.add_systems(Update, apply_hull_lost_remove_commands);
        let health = 100.0 * sections.len() as f32;
        let player = app
            .world_mut()
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections,
                        ..default()
                    }),
                    controller: SpaceshipController::Player(PlayerControllerConfig {
                        input_mapping,
                    }),
                    ..default()
                }),
            ))
            .id();
        app.world_mut()
            .entity_mut(player)
            .insert((EntityId("player".to_string()), Health::new(health)));
        app.update();
        for id in lost {
            let section = live_section(&mut app, id);
            app.world_mut().entity_mut(section).despawn();
        }
        app.update();
        (app, player)
    }

    fn live_section(app: &mut App, id: &str) -> Entity {
        app.world_mut()
            .query_filtered::<(Entity, &EntityId), With<SectionMarker>>()
            .iter(app.world())
            .find_map(|(entity, section)| (section.0 == id).then_some(entity))
            .unwrap_or_else(|| panic!("section '{id}' is not live"))
    }

    /// Why Remove refuses lost section `section` now, as the panel reads it.
    fn lost_refusal(app: &mut App, section: &str) -> Option<LostSectionRemoveRefusalType> {
        let section = section.to_string();
        app.world_mut()
            .run_system_once(
                move |site: StationSite,
                      q_call: Query<&ShipRescueCall, With<PlayerSpaceshipMarker>>| {
                    let resolved = site
                        .resolve(StationSiteType::Refit)
                        .expect("the player ship resolves");
                    resolved.lost_remove_refusal(q_call.get(resolved.player).ok(), None, &section)
                },
            )
            .expect("the refusal system runs")
    }

    fn remove_lost(app: &mut App, section: &str) {
        app.world_mut().write_message(LostSectionRemoveCommand {
            section: section.to_string(),
        });
        app.update();
    }

    fn design_ids(app: &App, ship: Entity) -> Vec<String> {
        app.world()
            .get::<ShipDesignSections>(ship)
            .expect("the ship keeps its design")
            .0
            .iter()
            .map(|section| section.id.clone())
            .collect()
    }

    /// Assert that Remove refuses lost section `section` with `refusal` and
    /// that a command raised for it anyway leaves the design as it was.
    fn assert_stays(
        app: &mut App,
        ship: Entity,
        section: &str,
        refusal: LostSectionRemoveRefusalType,
    ) {
        assert_eq!(lost_refusal(app, section), Some(refusal), "{section}");
        let before = design_ids(app, ship);
        remove_lost(app, section);
        assert_eq!(design_ids(app, ship), before, "{section} stays");
    }

    /// Assert that Remove takes lost section `section` out of the design.
    fn assert_leaves(app: &mut App, ship: Entity, section: &str) {
        assert_eq!(lost_refusal(app, section), None, "{section}");
        remove_lost(app, section);
        assert!(
            !design_ids(app, ship).iter().any(|id| id == section),
            "{section} leaves the design"
        );
    }

    /// An undocked removal takes the lost section out of both designs and its
    /// key, lowers the hull's health pool and the RCS capacity, gives nothing
    /// back and clears the pick. The ship saved after it loads without the
    /// section.
    #[test]
    fn an_undocked_removal_of_a_lost_section_shrinks_the_design_and_survives_a_save_and_load() {
        // A column of 67 sections, a bound drive at each end.
        let ids: Vec<String> = (0..67).map(|at| format!("part_{at:02}")).collect();
        let sections = ids
            .iter()
            .enumerate()
            .map(|(at, id)| {
                let position = Vec3::new(0.0, 0.0, at as f32);
                if at == 0 || at == 66 {
                    drive(id, position)
                } else {
                    plate(id, position)
                }
            })
            .collect();
        let key = vec![InputSource::Keyboard(KeyCode::KeyT)];
        let mapping = BTreeMap::from([
            ("part_00".to_string(), key.clone()),
            ("part_66".to_string(), key.clone()),
        ]);
        let (mut app, ship) = lost_app(sections, mapping, &["part_66"]);
        let capacity = RcsBudget::capacity_for_sections(66);
        assert_ne!(capacity, RcsBudget::capacity_for_sections(67));
        app.world_mut().get_mut::<RcsBudget>(ship).unwrap().spent =
            RcsBudget::capacity_for_sections(67);
        app.world_mut().resource_mut::<HullRuntime>().selected_lost = Some("part_66".to_string());
        let hold = app.world().get::<ShipInventory>(ship).cloned();

        assert_leaves(&mut app, ship, "part_66");

        let kept = &ids[..66];
        let kept_mapping = BTreeMap::from([("part_00".to_string(), key)]);
        let assert_shrunk = |app: &mut App, ship: Entity| {
            assert_eq!(design_ids(app, ship), kept);
            let world = app.world();
            let Some(SpaceshipDesign(ShipDesignSource::Inline(owned))) =
                world.get::<SpaceshipDesign>(ship)
            else {
                panic!("a removal saves the design inline");
            };
            let owned: Vec<&str> = owned.sections.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(owned, kept);
            let Some(SpaceshipController::Player(config)) = world.get::<SpaceshipController>(ship)
            else {
                panic!("the controller stays the player's");
            };
            assert_eq!(config.input_mapping, kept_mapping);
            let rcs = world.get::<RcsBudget>(ship).expect("the ship has RCS");
            assert_eq!(rcs.capacity, capacity);
            assert!(rcs.spent <= capacity);
            let health = world.get::<Health>(ship).expect("the root has health");
            assert_eq!(health.max, 6600.0);
            assert_eq!(
                app.world_mut()
                    .query_filtered::<(), With<SectionMarker>>()
                    .iter(app.world())
                    .count(),
                66
            );
        };
        assert_shrunk(&mut app, ship);
        assert_eq!(app.world().get::<ShipInventory>(ship).cloned(), hold);
        assert!(app
            .world()
            .get::<ShipInventoryReports>(ship)
            .is_none_or(|reports| reports.0.is_empty()));
        assert_eq!(app.world().resource::<HullRuntime>().selected_lost, None);

        let frozen = freeze_ship(app.world(), ship).expect("the ship is settled");
        let saved = ron::to_string(&frozen).expect("the ship saves");
        let loaded: FrozenShip = ron::from_str(&saved).expect("the save loads");
        app.world_mut().entity_mut(ship).despawn();
        let world = app.world_mut();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        let ship = thawed.id();
        thaw_ship(&mut thawed, loaded);
        world.flush();
        app.update();
        assert_shrunk(&mut app, ship);

        // A loaded ship codes its design anew: the In progress row and the
        // Cancel name of a job that started as `HULL-2` take the code its
        // section's badge shows now.
        let (mut app, ship) = lost_app(
            vec![
                plate("b", Vec3::ZERO),
                plate("c", Vec3::Z),
                plate("a", Vec3::NEG_Z),
            ],
            BTreeMap::new(),
            &["a"],
        );
        app.init_resource::<HullViewSubject>();
        app.insert_resource(InterfaceIcons::blank());
        app.world_mut()
            .run_system_once(assign_section_codes)
            .expect("the codes assign");
        assert_leaves(&mut app, ship, "a");
        let b = live_section(&mut app, "b");
        let code_of = |app: &App, section| {
            let code = app.world().get::<SectionCode>(section);
            code.expect("a live section has a code").0.clone()
        };
        assert_eq!(code_of(&app, b), "HULL-2");
        app.world_mut().get_mut::<Health>(b).unwrap().current = 40.0;
        let job = RepairJob::plates(
            "b".to_string(),
            b,
            code_of(&app, b),
            1,
            ("base/HullPlate".into(), 20.0, 4.0),
        );
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![job]));

        let frozen = freeze_ship(app.world(), ship).expect("the ship is settled");
        let saved = ron::to_string(&frozen).expect("the ship saves");
        let loaded: FrozenShip = ron::from_str(&saved).expect("the save loads");
        app.world_mut().entity_mut(ship).despawn();
        let world = app.world_mut();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        let ship = thawed.id();
        thaw_ship(&mut thawed, loaded);
        world.flush();
        app.update();
        app.world_mut()
            .run_system_once(assign_section_codes)
            .expect("the codes assign");
        app.world_mut()
            .spawn((HullQueueRows::default(), Node::default()));
        app.world_mut()
            .run_system_once(update_hull_queue)
            .expect("the rows spawn");

        let b = live_section(&mut app, "b");
        assert_eq!(code_of(&app, b), "HULL-1");
        let jobs = app.world().get::<ShipRepairJobs>(ship).expect("jobs load");
        assert_eq!(jobs.0[0].code, "HULL-2", "the saved label stays");
        let cancels: Vec<String> = app
            .world_mut()
            .query::<&Name>()
            .iter(app.world())
            .filter(|name| name.as_str().starts_with("HullRepairCancel-"))
            .map(|name| name.as_str().to_string())
            .collect();
        assert_eq!(cancels, ["HullRepairCancel-HULL-1"]);
        let texts: Vec<String> = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect();
        assert!(texts.iter().any(|text| text == "HULL-1"), "{texts:?}");
        assert!(!texts.iter().any(|text| text == "HULL-2"), "{texts:?}");
    }

    /// A lost section a pending SOS call rebuilds stays until the call is
    /// gone. A run that hides Refit then shows no Remove for it and ignores a
    /// command raised anyway.
    #[test]
    fn a_lost_section_a_pending_sos_call_rebuilds_is_not_removed() {
        let (mut app, ship) = lost_app(
            vec![plate("core", Vec3::ZERO), plate("aft", Vec3::Z)],
            BTreeMap::new(),
            &["aft"],
        );
        app.world_mut().entity_mut(ship).insert(ShipRescueCall::new(
            GeneratedBodyId::new(SectorCoord::new(2, 0, -1), "cluster_station", 0),
            CivilizationId {
                world_seed: 7,
                node: [1, 0, 0],
            },
            Meters3::new(10.0, 20.0, 30.0),
            vec![RescueRebuild {
                section: "aft".to_string(),
                code: "HULL-1".to_string(),
            }],
        ));
        assert_stays(
            &mut app,
            ship,
            "aft",
            LostSectionRemoveRefusalType::RescueCall,
        );
        app.world_mut().entity_mut(ship).remove::<ShipRescueCall>();

        app.init_resource::<HullViewSubject>();
        app.init_resource::<HeldPart>();
        app.init_resource::<InputBindings>();
        app.insert_resource(InterfaceIcons::blank());
        app.world_mut().resource_mut::<HullRuntime>().selected_lost = Some("aft".to_string());
        let button = app
            .world_mut()
            .spawn((
                HullPanelButton::Delete,
                VerbGate::Hidden,
                Tooltip::default(),
            ))
            .id();
        let remove_gate = |app: &mut App| {
            app.world_mut()
                .run_system_once(update_hull_panel)
                .expect("the panel system runs");
            app.world().get::<VerbGate>(button).cloned()
        };
        assert_eq!(remove_gate(&mut app), Some(VerbGate::Ready));
        let without_refit: Vec<InterfaceFeatureType> = InterfaceFeatureType::ALL
            .into_iter()
            .filter(|feature| *feature != InterfaceFeatureType::Refit)
            .collect();
        app.insert_resource(InterfaceFeatures::from_list(&without_refit));
        assert_eq!(remove_gate(&mut app), Some(VerbGate::Hidden));
        let before = design_ids(&app, ship);
        remove_lost(&mut app, "aft");
        assert_eq!(design_ids(&app, ship), before, "a hidden Refit keeps it");

        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        assert_leaves(&mut app, ship, "aft");
    }

    /// A lost section that is the only way back to another lost one stays
    /// until the outer one is gone.
    #[test]
    fn a_lost_section_another_lost_section_mounts_on_is_not_removed() {
        let (mut app, ship) = lost_app(
            vec![
                plate("core", Vec3::ZERO),
                plate("arm", Vec3::X),
                plate("tip", Vec3::X * 2.0),
            ],
            BTreeMap::new(),
            &["arm", "tip"],
        );
        assert_stays(
            &mut app,
            ship,
            "arm",
            LostSectionRemoveRefusalType::HoldsMount,
        );
        assert_leaves(&mut app, ship, "tip");
        assert_leaves(&mut app, ship, "arm");
    }

    /// The only thruster of a design stays when lost; a lost one beside a
    /// working one leaves. With no working thruster, the only lost one a
    /// rebuild reaches stays; a second one in reach lets it leave.
    #[test]
    fn the_last_thruster_of_a_design_is_not_removed() {
        let (mut app, ship) = lost_app(
            vec![plate("core", Vec3::ZERO), drive("drive_a", Vec3::NEG_Z)],
            BTreeMap::new(),
            &["drive_a"],
        );
        assert_stays(
            &mut app,
            ship,
            "drive_a",
            LostSectionRemoveRefusalType::LastThruster,
        );

        let (mut app, ship) = lost_app(
            vec![
                plate("core", Vec3::ZERO),
                drive("drive_a", Vec3::NEG_Z),
                drive("drive_b", Vec3::NEG_X),
            ],
            BTreeMap::new(),
            &["drive_a"],
        );
        assert_leaves(&mut app, ship, "drive_a");

        let both_lost = |second: Vec3| {
            lost_app(
                vec![
                    plate("core", Vec3::ZERO),
                    drive("drive_a", Vec3::NEG_Z),
                    drive("drive_b", second),
                ],
                BTreeMap::new(),
                &["drive_a", "drive_b"],
            )
        };
        // Two cells out with nothing between: no rebuild reaches it.
        let (mut app, ship) = both_lost(Vec3::X * 3.0);
        assert_stays(
            &mut app,
            ship,
            "drive_a",
            LostSectionRemoveRefusalType::LastThruster,
        );
        let (mut app, ship) = both_lost(Vec3::NEG_X);
        assert_leaves(&mut app, ship, "drive_a");
    }

    /// With no working computer or port, the last lost one a rebuild could
    /// restore stays: a dead one does not count, and of two lost ones only
    /// one leaves. A working one lets the lost one leave.
    #[test]
    fn the_last_rebuildable_controller_or_port_with_no_working_one_is_not_removed() {
        type Family = fn(&str, Vec3) -> SpaceshipSectionConfig;
        let families: [(Family, LostSectionRemoveRefusalType); 2] = [
            (computer, LostSectionRemoveRefusalType::LastController),
            (dock, LostSectionRemoveRefusalType::LastDockingPort),
        ];
        for (family, refusal) in families {
            let sections = || {
                vec![
                    plate("core", Vec3::ZERO),
                    family("first", Vec3::X),
                    family("second", Vec3::NEG_X),
                ]
            };
            let (mut app, ship) = lost_app(sections(), BTreeMap::new(), &["first"]);
            let second = live_section(&mut app, "second");
            app.world_mut()
                .entity_mut(second)
                .insert(SectionInactiveMarker);
            assert_stays(&mut app, ship, "first", refusal);
            app.world_mut()
                .entity_mut(second)
                .remove::<SectionInactiveMarker>();
            assert_leaves(&mut app, ship, "first");

            let (mut app, ship) = lost_app(sections(), BTreeMap::new(), &["first", "second"]);
            assert_leaves(&mut app, ship, "first");
            assert_stays(&mut app, ship, "second", refusal);
        }
    }
}
