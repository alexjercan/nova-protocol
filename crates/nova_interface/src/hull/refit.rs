//! The Hull pane's Add action and the refit readings it shares.
//!
//! The placement ghost (`super::ghost`) raises a [`SectionAddCommand`] when a
//! click lands on a valid ghost; [`apply_hull_add_commands`] fits it with
//! [`section_add_fit`], plans it with [`plan_section_add`], takes the parts
//! and the credits, and raises the [`SectionAddRequest`] the scenario crate
//! adds the section from.
//!
//! A refusal is one tag word ([`payment_refusal_tag`], [`add_refusal_tag`]);
//! a refused command changes nothing and buzzes.
//!
//! Touch this module when changing what Add takes or how a refusal reads.

use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    prelude::*,
};
use nova_events::prelude::{CreditChangeCauseType, EntityId};
use nova_gameplay::prelude::*;
use nova_input::prelude::InputSource;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_world_base::prelude::largest_visitor;

use super::{
    delete::build_fault_tag,
    rebuild::{ResolvedSite, StationSite, StationSiteType},
    scene::HullRuntime,
};

/// The word for a recipe that cannot be paid: the price itself when the
/// ship is short of credits, else what is short. Add and the Placing block
/// share it.
pub(crate) fn payment_refusal_tag(refusal: &RecipePaymentRefusalType) -> String {
    match refusal {
        RecipePaymentRefusalType::MissingParts { .. } => "PARTS".to_string(),
        RecipePaymentRefusalType::InsufficientCredits { need, .. } => cr_text(*need),
        RecipePaymentRefusalType::CreditOverflow => "PRICE".to_string(),
    }
}

impl ResolvedSite<'_> {
    /// The design section the selected entity `selected` is, when it is a
    /// live section of this ship's design.
    pub(crate) fn selected_section(&self, selected: Option<Entity>) -> Option<&DesignSection> {
        let selected = selected?;
        let live = self.live.iter().find(|live| live.entity == selected)?;
        self.design.get(&live.id)
    }

    /// The ship the live sections make, at their design mounts, in
    /// [`ResolvedSite::live`] order: what the refit checks read.
    ///
    /// # Panics
    ///
    /// On a live section the design lacks: every live section of an
    /// authored ship spawned from a design section.
    pub(crate) fn placed(&self) -> Vec<RefitPlacedSection<'_>> {
        self.live
            .iter()
            .map(|live| {
                let design = self.design.get(&live.id).unwrap_or_else(|| {
                    panic!(
                        "refit: live section '{}' is not in the ship's design",
                        live.id
                    )
                });
                RefitPlacedSection {
                    position: design.position,
                    rotation: design.rotation,
                    config: &design.config,
                    working: live.working,
                }
            })
            .collect()
    }
}

/// Select the section an add placed once its entity is live, so the panel
/// shows it.
pub(crate) fn reselect_placed_section(
    mut runtime: ResMut<HullRuntime>,
    q_player: Query<&Children, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_sections: Query<&EntityId, With<SectionMarker>>,
) {
    let Some(id) = runtime.reselect.clone() else {
        return;
    };
    let found = q_player.single().ok().and_then(|children| {
        children.iter().find(|child| {
            q_sections
                .get(*child)
                .is_ok_and(|entity_id| entity_id.0 == id)
        })
    });
    if let Some(entity) = found {
        runtime.selected = Some(entity);
        runtime.reselect = None;
    }
}

/// A request to add a catalogue part at a free socket of a live section of
/// the player ship, raised by a click on a valid placement ghost.
#[derive(Message, Clone, Debug)]
pub struct SectionAddCommand {
    /// The design section id the part mounts on.
    pub section: String,
    /// The socket id of that section the part mates.
    pub point: String,
    /// The catalogue part to add.
    pub prototype: String,
    /// How the part mates the socket.
    pub mount: MountPose,
}

/// The player binding components a live section may carry, beside its id
/// and class.
pub(crate) type SectionBindingRow = (
    &'static EntityId,
    &'static SectionClass,
    Option<&'static SpaceshipThrusterInputBinding>,
    Option<&'static SpaceshipTurretInputBinding>,
    Option<&'static SpaceshipTorpedoInputBinding>,
    Option<&'static SpaceshipRailgunInputBinding>,
    Option<&'static SpaceshipMiningInputBinding>,
);

/// The bindings the live sections of `site` carry, as
/// [`added_section_binds`] reads them.
pub(crate) fn live_bindings(
    site: &ResolvedSite<'_>,
    q_bindings: &Query<SectionBindingRow, With<SectionMarker>>,
) -> Vec<(String, SectionClass, Vec<InputSource>)> {
    site.live
        .iter()
        .filter_map(|live| q_bindings.get(live.entity).ok())
        .filter_map(|(id, class, thruster, turret, torpedo, railgun, mining)| {
            let sources = thruster
                .map(|binding| &binding.0)
                .or_else(|| turret.map(|binding| &binding.0))
                .or_else(|| torpedo.map(|binding| &binding.0))
                .or_else(|| railgun.map(|binding| &binding.0))
                .or_else(|| mining.map(|binding| &binding.0))?;
            Some((id.0.clone(), *class, sources.clone()))
        })
        .collect()
}

/// The word for a refused add, on the placement ghost's callout.
pub(crate) fn add_refusal_tag(refusal: &SectionAddRefusalType) -> String {
    match refusal {
        SectionAddRefusalType::NotDocked | SectionAddRefusalType::NoRefitSite => {
            "NO REFIT".to_string()
        }
        SectionAddRefusalType::Blueprint(SectionFitRefusalType::NotResearched) => {
            "NO BLUEPRINT".to_string()
        }

        SectionAddRefusalType::NoDrive => "NO DRIVE".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::Occupied) => "TAKEN".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::NoSockets) => "NO SOCKET".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::Overlap) => "OVERLAP".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::Obstructed) => "BLOCKED".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::Berth) => "BERTH".to_string(),
        SectionAddRefusalType::Fit(SectionAddFaultType::Build(fault)) => {
            build_fault_tag(fault).to_string()
        }
        SectionAddRefusalType::NoFreeKey => "NO KEY".to_string(),
        SectionAddRefusalType::NoRecipe => "No assembly recipe".to_string(),
        SectionAddRefusalType::Payment(refusal) => payment_refusal_tag(refusal),
    }
}

impl ResolvedSite<'_> {
    /// Every section of the design placed at its mount, and the indices of
    /// the live ones, as the add rule reads them. A lost section is not
    /// working; only the live ones reach the post-build checks.
    pub(crate) fn refit_design(&self) -> (Vec<RefitPlacedSection<'_>>, Vec<usize>) {
        let placed = self
            .design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: self
                    .live
                    .iter()
                    .any(|live| live.id == section.id && live.working),
            })
            .collect();
        let live = self
            .design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| self.live.iter().any(|live| live.id == section.id))
            .map(|(index, _)| index)
            .collect();
        (placed, live)
    }

    /// The design index of design section `section`.
    pub(crate) fn design_index(&self, section: &DesignSection) -> usize {
        self.design
            .0
            .iter()
            .position(|other| other.id == section.id)
            .expect("a design section is in its design")
    }

    /// A key for the ship's design, its live sections and one point, so a
    /// cache of fits knows when to redo them.
    pub(crate) fn fit_key(&self, section: &DesignSection, point: usize) -> u64 {
        let mut hasher = DefaultHasher::new();
        section.id.hash(&mut hasher);
        point.hash(&mut hasher);
        for design in &self.design.0 {
            design.id.hash(&mut hasher);
            design.config.base.id.hash(&mut hasher);
        }
        for live in &self.live {
            live.id.hash(&mut hasher);
        }
        hasher.finish()
    }

    /// Plan adding `offered` with the fit `fit` against the hold `own`, the
    /// balance `own_cr`, the live bindings `bound` and the docked partner's
    /// stock and balance.
    #[expect(
        clippy::too_many_arguments,
        reason = "the part, its fit, the bindings, both holds and both balances"
    )]
    pub(crate) fn plan_add(
        &self,
        items: &GameItems,
        recipes: &GameRecipes,
        offered: &SectionConfig,
        fit: Result<(Vec3, Quat), SectionAddFaultType>,
        bound: &[(String, SectionClass, Vec<InputSource>)],
        own: &ShipInventory,
        own_cr: u32,
        partner: Option<(&ShipInventory, u32)>,
        storage: Option<&StationStorage>,
    ) -> Result<SectionAddPlan, SectionAddRefusalType> {
        let partner = self.station_partner(partner);
        // A site with no fitting offers no Refit, which the plan refuses
        // before it reads one.
        let Some(fitting) = self.fitting.as_deref() else {
            return Err(match partner {
                Some(_) => SectionAddRefusalType::NoRefitSite,
                None => SectionAddRefusalType::NotDocked,
            });
        };
        plan_section_add(
            items,
            recipes,
            offered,
            fit,
            bound
                .iter()
                .map(|(id, class, sources)| (id.as_str(), *class, sources.as_slice())),
            partner,
            fitting,
            own,
            own_cr,
            (self.owned, storage),
        )
    }
}

/// Apply [`SectionAddCommand`]s by the [`section_add_fit`] and
/// [`plan_section_add`] rules: debit the quoted cargo, owned Storage and
/// purchases, pay the station, queue one `Added` report,
/// and raise the [`SectionAddRequest`] that mounts the part at full health
/// under [`added_section_id`]. A refusal changes nothing and buzzes.
pub(crate) fn apply_hull_add_commands(
    mut messages: MessageReader<SectionAddCommand>,
    mut ops: HullAddOps,
) {
    // One add a frame: the added section does not enter the design until
    // Commands flush. Consume the remaining clicks without a stale fit.
    let mut added = false;
    for command in messages.read() {
        if !added {
            match ops.apply(command) {
                Ok(_) => added = true,
                Err(_) => play_menu_deny(&mut ops.commands, ops.bank.as_deref()),
            }
        }
    }
}

/// Place and pay for a named section at the controlled hull's Refit site,
/// using the same operation as the Hull pane. Return the new section ID.
pub fn run_section_add(world: &mut World, command: SectionAddCommand) -> Result<String, String> {
    world
        .run_system_once_with(
            |In(command): In<SectionAddCommand>, mut ops: HullAddOps| ops.apply(&command),
            command,
        )
        .map_err(|_| "Refit is unavailable".to_string())?
}

#[derive(SystemParam)]
pub(crate) struct HullAddOps<'w, 's> {
    runtime: ResMut<'w, HullRuntime>,
    commands: Commands<'w, 's>,
    items: Option<Res<'w, GameItems>>,
    sections: Option<Res<'w, GameSections>>,
    recipes: Option<Res<'w, GameRecipes>>,
    site: StationSite<'w, 's>,
    q_bindings: Query<'w, 's, SectionBindingRow, With<SectionMarker>>,
    q_holds: SiteHolds<'w, 's>,
    q_storage: Query<'w, 's, &'static mut StationStorage, With<StationMarker>>,
    bank: Option<Res<'w, SoundBank<UiSfx>>>,
}

impl HullAddOps<'_, '_> {
    fn apply(&mut self, command: &SectionAddCommand) -> Result<String, String> {
        let Self {
            runtime,
            commands,
            items,
            sections,
            recipes,
            site,
            q_bindings,
            q_holds,
            q_storage,
            bank,
        } = self;
        let resolved = site
            .resolve(StationSiteType::Refit)
            .ok_or("no Refit site for the controlled hull")?;
        let items = items.as_deref().ok_or("no item catalogue is loaded")?;
        let sections = sections
            .as_deref()
            .ok_or("no section catalogue is loaded")?;
        let recipes = recipes.as_deref().ok_or("no recipe catalogue is loaded")?;
        let section = resolved
            .design
            .get(&command.section)
            .ok_or_else(|| format!("the design has no section '{}'", command.section))?;
        if !resolved.live.iter().any(|live| live.id == section.id) {
            return Err("the socket's section is not live".into());
        }
        let point = section
            .config
            .base
            .link_points
            .iter()
            .position(|socket| socket.id == command.point)
            .ok_or_else(|| {
                format!(
                    "section '{}' has no socket '{}'",
                    command.section, command.point
                )
            })?;
        let offered = sections
            .get_section(&command.prototype)
            .ok_or_else(|| format!("the section catalogue has no part '{}'", command.prototype))?;
        let codes = resolved.codes();
        let code = codes
            .get(&section.id)
            .expect("a design section has a code")
            .to_string();
        let planned = {
            let (placed, live) = resolved.refit_design();
            let fit = section_add_fit(
                &placed,
                &live,
                resolved.design_index(section),
                point,
                offered,
                command.mount,
                &site.partner_colliders(&resolved),
                &largest_visitor(),
            );
            let bound = live_bindings(&resolved, q_bindings);
            let (own, own_cr, _) = q_holds
                .get(resolved.player)
                .expect("the player ship carries a ShipInventory and ShipCredits");
            let partner = resolved.site_stock(|site| {
                q_holds
                    .get(site)
                    .ok()
                    .map(|(stock, credits, _)| (stock, credits.0))
            });
            let storage = resolved.partner.and_then(|(at, ..)| q_storage.get(at).ok());
            resolved.plan_add(
                items, recipes, offered, fit, &bound, own, own_cr.0, partner, storage,
            )
        };
        let plan = planned.map_err(|why| format!("{} ({why:?})", add_refusal_tag(&why)))?;
        let payment = &plan.payment;
        let (site, ..) = resolved.partner.expect("a planned add has a site");
        if !payment.from_storage.is_empty() {
            let mut storage = q_storage
                .get_mut(site)
                .expect("Place planned against owned Storage");
            for (item, &count) in &payment.from_storage {
                storage.remove(item, count);
            }
        }
        pay_at_site(
            q_holds,
            resolved.player,
            site,
            payment,
            CreditChangeCauseType::Add,
        );
        let (.., mut own_reports) = q_holds
            .get_mut(resolved.player)
            .expect("the controlled hull carries a hold");
        let class = offered.kind.class();
        let id = added_section_id(resolved.design, class);
        let new_code = codes.free(class);
        own_reports.0.push(ShipInventoryReport::Added {
            section: new_code.clone(),
            part: offered.base.id.clone(),
            at: code.clone(),
            point: command.point.clone(),
            parts: recipes
                .section_recipe(&offered.base.id)
                .expect("planned add has a recipe")
                .inputs
                .iter()
                .cloned()
                .collect(),
            price_cr: payment.price_cr,
        });
        commands.trigger(SectionAddRequest {
            entity: resolved.player,
            section: id.clone(),
            prototype: offered.base.id.clone(),
            position: plan.position,
            rotation: plan.rotation,
            bindings: plan.bindings.clone(),
        });
        runtime.reselect = Some(id.clone());
        play_menu_select(commands, bank.as_deref());
        Ok(id)
    }
}
