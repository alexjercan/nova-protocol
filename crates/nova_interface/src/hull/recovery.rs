//! The Hull pane's recovery presses and its pending rebuilds.
//!
//! Repair and Rebuild raise one ordered stream of
//! [`SectionRecoveryCommand`]s. [`apply_hull_recovery_commands`] applies
//! them in write order, one at a time, and flushes each before the next, so
//! a press sees every job and craft step the press before it added, a Repair
//! and a Rebuild mixed in one frame included.
//!
//! A Repair press starts a timed plate job by [`start_plate_repair`] from
//! the plates no job claims. A Rebuild press needs a dock at a living
//! station that builds the part, a lost section, a
//! mount and no job on the section, as [`RebuildSite`] plans it. When the
//! free hold and the station can pay, the station rebuilds at once
//! ([`ResolvedRebuildSite::rebuild`]). When only parts are short, the press
//! starts a rebuild job and queues the craft of its shortage in the same
//! step: what the job's claim ([`claim_parts`]) and the station's stock do
//! not cover. A planner refusal changes nothing and buzzes; Rebuild's gate
//! shows it first. Any other refusal also changes nothing and buzzes.
//!
//! [`rebuild_pending_sections`] runs a waiting rebuild job later, by the
//! same plan. The presses apply before it in a frame, so a job a press
//! starts is checked in the same frame.
//!
//! Touch this module when changing how a Repair or Rebuild press starts.

use bevy::{
    ecs::system::{SystemParam, SystemState},
    prelude::*,
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;

use super::{
    panel::CardPlanner,
    sections::{start_plate_repair, SectionCode},
};

/// A Repair or Rebuild press on one section of the player ship. Every press
/// joins one stream, so its order is the order the player pressed in.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct SectionRecoveryCommand {
    /// The design section id.
    pub section: String,
    /// What the press asks for.
    pub ask: RecoveryAskType,
}

/// What a [`SectionRecoveryCommand`] asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryAskType {
    /// A timed plate repair of a live section.
    Repair {
        /// Exact whole plates selected when the press was raised.
        plates: u32,
    },
    /// A station rebuild of a lost section.
    Rebuild,
}

/// What a Repair press reads and writes.
#[derive(SystemParam)]
pub(crate) struct RepairPress<'w, 's> {
    q_player: Query<
        'w,
        's,
        (
            Entity,
            &'static ShipInventory,
            Option<&'static mut ShipRepairJobs>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_view: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            &'static EntityId,
            &'static SectionCode,
            Option<&'static Health>,
            Has<IntegrityDisabledMarker>,
        ),
        With<SectionMarker>,
    >,
    repair_rules: Option<Res<'w, GameHullRepairs>>,
    repair_sections: Query<'w, 's, &'static SectionBuildConfig>,
    bank: Option<Res<'w, SoundBank<UiSfx>>>,
    commands: Commands<'w, 's>,
}

impl RepairPress<'_, '_> {
    /// Start a plate job on live section `section` for `plates` plates, or
    /// buzz a refusal: the disabled Repair and its Danger "/ max" already
    /// show why. A section that is not a live section of the player ship is
    /// skipped: every writer takes it from the pane's own list.
    fn press(&mut self, section: &str, plates: u32) {
        let Ok((player, inventory, jobs)) = self.q_player.single_mut() else {
            return;
        };
        let Some((entity, _, _, code, health, disabled)) = self
            .q_view
            .iter()
            .find(|(_, child, id, ..)| child.parent() == player && id.0 == section)
        else {
            return;
        };
        let prototype = self
            .repair_sections
            .get(entity)
            .map_or("", |config| config.0.base.id.as_str());
        let rule = resolve_repair_rule(prototype, self.repair_rules.as_deref());
        let plate = &rule.0;
        let (free, busy) = match jobs.as_deref() {
            Some(jobs) => (
                jobs.free_hold(inventory).count(plate),
                jobs.get(section).is_some(),
            ),
            None => (inventory.count(plate), false),
        };
        match start_plate_repair(
            &code.0, section, entity, health, disabled, busy, plates, free, rule,
        ) {
            Some(job) => {
                match jobs {
                    Some(mut jobs) => jobs.push(job),
                    None => {
                        self.commands
                            .entity(player)
                            .insert(ShipRepairJobs(vec![job]));
                    }
                }
                play_menu_select(&mut self.commands, self.bank.as_deref());
            }
            None => play_menu_deny(&mut self.commands, self.bank.as_deref()),
        }
    }
}

/// What a Rebuild press reads and writes.
#[derive(SystemParam)]
pub(crate) struct RebuildPress<'w, 's> {
    commands: Commands<'w, 's>,
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    site: RebuildSite<'w, 's>,
    holds: ParamSet<'w, 's, (SiteHolds<'w, 's>, Option<CardPlanner<'w, 's>>)>,
    q_jobs: Query<'w, 's, &'static ShipRepairJobs>,
    q_codes: Query<'w, 's, &'static ShipSectionCodes>,
    bank: Option<Res<'w, SoundBank<UiSfx>>>,
}

/// What a Rebuild press did.
enum RebuildOutcome {
    /// Nothing changed.
    Refused(String),
    /// The station rebuilt the section at once.
    Rebuilt,
    /// A rebuild job starts and queues `steps`, the craft of its shortage,
    /// whose inputs and costs the press already took.
    Pending {
        job: RepairJob,
        steps: Vec<CraftPlanStep>,
    },
}

impl RebuildPress<'_, '_> {
    /// Rebuild lost section `section` at once, or start its rebuild job with
    /// the craft of its shortage, or refuse; see the module docs.
    fn press(&mut self, section: &str) -> RebuildOutcome {
        let Some(items) = self.items.as_deref() else {
            return RebuildOutcome::Refused("no item catalogue is loaded".into());
        };
        let Some(recipes) = self.recipes.as_deref() else {
            return RebuildOutcome::Refused("no recipe catalogue is loaded".into());
        };
        let Some(resolved) = self.site.resolve() else {
            play_menu_deny(&mut self.commands, self.bank.as_deref());
            return RebuildOutcome::Refused("no rebuild site for the controlled hull".into());
        };
        let Some(design) = resolved.design.get(section) else {
            play_menu_deny(&mut self.commands, self.bank.as_deref());
            return RebuildOutcome::Refused(format!("the design has no section '{section}'"));
        };
        let code = ShipSectionCodes::of(self.q_codes.get(resolved.player).ok(), resolved.design)
            .get(&design.id)
            .expect("a design section has a code")
            .to_string();
        let jobs = self
            .q_jobs
            .get(resolved.player)
            .ok()
            .cloned()
            .unwrap_or_default();
        if jobs.get(section).is_some() {
            play_menu_deny(&mut self.commands, self.bank.as_deref());
            return RebuildOutcome::Refused(format!("'{section}' already has a recovery job"));
        }
        let (planned, stock) = {
            let q_holds = self.holds.p0();
            let (own, own_cr, _) = q_holds
                .get(resolved.player)
                .expect("the player ship carries a ShipInventory and ShipCredits");
            let free = jobs.free_hold(own);
            let partner = resolved.site_stock(|site| {
                q_holds
                    .get(site)
                    .ok()
                    .map(|(stock, credits, _)| (stock, credits.0))
            });
            let stock = partner.map(|(stock, _)| stock.clone()).unwrap_or_default();
            (
                resolved.plan(items, recipes, design, &free, own_cr.0, partner),
                stock,
            )
        };
        match planned {
            Ok(payment) => {
                play_menu_select(&mut self.commands, self.bank.as_deref());
                resolved.rebuild(
                    &mut self.holds.p0(),
                    &mut self.commands,
                    design,
                    code,
                    &payment,
                );
                RebuildOutcome::Rebuilt
            }
            Err(SectionRebuildRefusalType::Payment(RecipePaymentRefusalType::MissingParts {
                ..
            })) => {
                let job = RepairJob::rebuild(
                    design.id.clone(),
                    code,
                    recipes
                        .section_recipe(&design.config.base.id)
                        .expect("planned rebuild has a recipe")
                        .inputs
                        .iter()
                        .cloned()
                        .collect(),
                );
                let Some(mut planner) = self.holds.p1() else {
                    play_menu_deny(&mut self.commands, self.bank.as_deref());
                    return RebuildOutcome::Refused("missing parts and no craft site".into());
                };
                match planner.rebuild_parts_plan(&job, &stock) {
                    Ok(planned) => {
                        let steps = match planned {
                            Some((site, plan)) => {
                                planner.take(&site, &plan);
                                plan.steps
                            }
                            None => Vec::new(),
                        };
                        play_menu_select(&mut self.commands, self.bank.as_deref());
                        RebuildOutcome::Pending { job, steps }
                    }
                    Err(refusal) => {
                        info!("rebuild: the parts of {section} refused: {refusal:?}");
                        play_menu_deny(&mut self.commands, self.bank.as_deref());
                        RebuildOutcome::Refused(format!("the parts plan was refused: {refusal:?}"))
                    }
                }
            }
            Err(refusal) => {
                info!("rebuild: {section} refused: {refusal:?}");
                play_menu_deny(&mut self.commands, self.bank.as_deref());
                RebuildOutcome::Refused(format!("{refusal:?}"))
            }
        }
    }
}

/// Apply every [`SectionRecoveryCommand`] in write order, flushing each
/// press before the next; see the module docs.
///
/// One station rebuild a frame: a rebuilt section's mount points join the
/// site's live sections only after the frame's spawn, so a later Rebuild
/// press in the same frame is refused.
pub(crate) fn apply_hull_recovery_commands(
    world: &mut World,
    reader: &mut SystemState<MessageReader<'static, 'static, SectionRecoveryCommand>>,
    repair: &mut SystemState<RepairPress<'static, 'static>>,
    rebuild: &mut SystemState<RebuildPress<'static, 'static>>,
) {
    const VALID: &str = "a press reads only optional resources and queries";
    let presses: Vec<SectionRecoveryCommand> = reader
        .get_mut(world)
        .expect(VALID)
        .read()
        .cloned()
        .collect();
    let mut rebuilt = false;
    for press in presses {
        match press.ask {
            RecoveryAskType::Repair { plates } => {
                repair
                    .get_mut(world)
                    .expect(VALID)
                    .press(&press.section, plates);
                repair.apply(world);
            }
            RecoveryAskType::Rebuild if rebuilt => {
                let mut state =
                    SystemState::<(Commands, Option<Res<SoundBank<UiSfx>>>)>::new(world);
                let (mut commands, bank) = state.get_mut(world).expect(VALID);
                play_menu_deny(&mut commands, bank.as_deref());
                state.apply(world);
            }
            RecoveryAskType::Rebuild => {
                let outcome = rebuild.get_mut(world).expect(VALID).press(&press.section);
                rebuild.apply(world);
                match outcome {
                    RebuildOutcome::Refused(_) => {}
                    RebuildOutcome::Rebuilt => rebuilt = true,
                    RebuildOutcome::Pending { job, steps } => start_rebuild_job(world, job, &steps),
                }
            }
        }
    }
}

/// Apply the same paid Rebuild operation as the Hull pane, and report if
/// it rebuilt at once or started an ordinary craft and rebuild job.
pub fn run_section_rebuild(world: &mut World, section: &str) -> Result<&'static str, String> {
    let mut system = SystemState::<RebuildPress>::new(world);
    let outcome = system
        .get_mut(world)
        .map_err(|_| "rebuild is unavailable")?
        .press(section);
    system.apply(world);
    match outcome {
        RebuildOutcome::Refused(why) => Err(why),
        RebuildOutcome::Rebuilt => Ok("rebuilt"),
        RebuildOutcome::Pending { job, steps } => {
            start_rebuild_job(world, job, &steps);
            Ok("rebuild queued")
        }
    }
}

/// Push `job` behind the player ship's jobs and `steps` behind its craft
/// queue, labeled with the job's section.
///
/// # Panics
///
/// With no player ship: a press resolved one.
fn start_rebuild_job(world: &mut World, job: RepairJob, steps: &[CraftPlanStep]) {
    let player = world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .single(world)
        .expect("a Rebuild press resolved the player ship");
    let mut ship = world.entity_mut(player);
    if !steps.is_empty() {
        let section = job.section.clone();
        ship.entry::<ShipCraftQueue>()
            .or_default()
            .get_mut()
            .push(steps, Some(&section));
    }
    match ship.get_mut::<ShipRepairJobs>() {
        Some(mut jobs) => jobs.push(job),
        None => {
            ship.insert(ShipRepairJobs(vec![job]));
        }
    }
}
