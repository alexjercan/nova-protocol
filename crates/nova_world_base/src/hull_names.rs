//! Rename: the player names a ship or a station of theirs.
//!
//! A station is a hull that cannot carry thrusters, so one command, one
//! rule and one handler name both. A hull is the player's to rename when
//! the player owns it: a ship or a station marked owned
//! ([`OwnedShipMarker`], [`OwnedStationMarker`]), the controlled ship flown
//! on its own or an own fleet ship's terms ([`FlownTermsType`]), a worker on
//! an owned station's books with no hire, and a hull parked at a frozen
//! station. A hired ship keeps its owner's name.
//!
//! The rule is [`hull_name`]: the name is trimmed, holds 1 to
//! [`HULL_NAME_MAX_CHARS`] characters, none of them a control character,
//! and no other hull the player owns carries it, ignoring case. The panes
//! disable Rename while the typed name breaks the rule
//! ([`OwnedHulls::check`]); [`apply_hull_renames`] refuses it too.
//!
//! The name is the one every reader already reads: a live root's [`Name`],
//! a frozen body's ([`FrozenSectors::rename_body`]), a hull parked at a
//! frozen station ([`FrozenStation::rename_parked`]), and what the chart
//! saw at a station the player docked at ([`Chart::rename_station`]). The
//! save writes each of them as it is.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    Chart, OwnedShipMarker, OwnedStationMarker, SpaceshipRootMarker, StationMarker,
};
use nova_scenario::prelude::{FlownTerms, FlownTermsType};
use nova_world::prelude::{FrozenBodyType, FrozenSectors};

use crate::station_ledger::{StationLedgerSystems, StationLedgers};

/// The most characters a hull's name holds, after trimming.
pub const HULL_NAME_MAX_CHARS: usize = 24;

/// Why a name is refused, in check order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullNameRefusalType {
    /// The hull is not the player's to rename, or is gone.
    NotYours,
    /// Nothing is left after trimming.
    Empty,
    /// More than [`HULL_NAME_MAX_CHARS`] characters after trimming.
    TooLong,
    /// A control character.
    NotPrintable,
    /// Another hull the player owns carries the name, in any case.
    Taken,
}

/// `text` as a hull's name, trimmed, while no name of `taken` (the player's
/// other hulls) carries it in any case.
///
/// # Errors
///
/// The first [`HullNameRefusalType`] that holds.
pub fn hull_name<'a>(
    text: &str,
    taken: impl IntoIterator<Item = &'a str>,
) -> Result<String, HullNameRefusalType> {
    let name = text.trim();
    if name.is_empty() {
        return Err(HullNameRefusalType::Empty);
    }
    if name.chars().count() > HULL_NAME_MAX_CHARS {
        return Err(HullNameRefusalType::TooLong);
    }
    if name.chars().any(char::is_control) {
        return Err(HullNameRefusalType::NotPrintable);
    }
    let key = name.to_lowercase();
    if taken
        .into_iter()
        .any(|other| other.trim().to_lowercase() == key)
    {
        return Err(HullNameRefusalType::Taken);
    }
    Ok(name.to_string())
}

/// The hull a Rename names, live or frozen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HullRenameTargetType {
    /// A live root.
    Live(Entity),
    /// A generated hull by its id: an owned station or a worker on its
    /// books, live or frozen with its sector.
    Body(GeneratedBodyId),
    /// A hull parked at a frozen station: the station's body id and the
    /// hull's place in its parked list. A parked hull has no id of its own.
    Parked {
        /// The frozen station's body id.
        station: String,
        /// The hull's index in the station's parked list.
        at: usize,
    },
}

/// Name the hull `target` `name`, raised by Rename in the Ships and
/// Stations details and the Hull pane.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct HullRenameCommand {
    /// The hull to rename.
    pub target: HullRenameTargetType,
    /// The name as typed; the rule trims it.
    pub name: String,
}

/// A live root as [`OwnedHulls`] reads it: its name and id, whether it is
/// marked an owned ship, an owned station and a station, and its terms.
type LiveRoot<'a> = (
    Entity,
    Option<&'a Name>,
    Option<&'a GeneratedBodyId>,
    bool,
    bool,
    bool,
    Option<&'a FlownTerms>,
);

/// Every hull the player owns, live or frozen, and its name: what the
/// rename rule reads.
#[derive(SystemParam)]
pub struct OwnedHulls<'w, 's> {
    ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    roots: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Name>,
            Option<&'static GeneratedBodyId>,
            Has<OwnedShipMarker>,
            Has<OwnedStationMarker>,
            Has<StationMarker>,
            Option<&'static FlownTerms>,
        ),
        With<SpaceshipRootMarker>,
    >,
}

impl OwnedHulls<'_, '_> {
    /// Whether `id` works for an owned station as the player's own ship: on
    /// its books with no hire.
    fn own_worker(&self, id: &GeneratedBodyId) -> bool {
        self.ledgers.as_deref().is_some_and(|ledgers| {
            ledgers
                .iter()
                .any(|(_, ledger)| ledger.workers.get(id).is_some_and(|w| w.hire.is_none()))
        })
    }

    /// Whether the player owns the owned station `id`: it has books.
    fn own_station(&self, id: &GeneratedBodyId) -> bool {
        self.ledgers
            .as_deref()
            .is_some_and(|ledgers| ledgers.get(id).is_some())
    }

    /// Whether the live root `root` is the player's own.
    fn live_owned(&self, root: &LiveRoot<'_>) -> bool {
        let (_, _, id, ship, station, _, terms) = *root;
        ship || station
            || matches!(
                terms.map(|terms| &terms.0),
                Some(FlownTermsType::Own | FlownTermsType::Fleet { contract: None, .. })
            )
            || id.is_some_and(|id| self.own_worker(id))
    }

    /// The live root whose generated id is `id`.
    fn live_root(&self, id: &GeneratedBodyId) -> Option<Entity> {
        self.roots
            .iter()
            .find(|root| root.2 == Some(id))
            .map(|root| root.0)
    }

    /// `target` as it stands now, while the player owns it: a body that is
    /// live names its live root. `None` for a hull that is not the
    /// player's or is gone.
    pub fn resolve(&self, target: &HullRenameTargetType) -> Option<HullRenameTargetType> {
        match target {
            HullRenameTargetType::Live(entity) => self
                .roots
                .get(*entity)
                .ok()
                .filter(|root| self.live_owned(root))
                .map(|_| target.clone()),
            HullRenameTargetType::Body(id) => {
                if let Some(entity) = self.live_root(id) {
                    return self.resolve(&HullRenameTargetType::Live(entity));
                }
                let sectors = self.sectors.as_deref()?;
                let key = id.to_string();
                let station = self.own_station(id) && sectors.station(&key).is_some();
                let worker = self.own_worker(id) && sectors.ship(&key).is_some();
                (station || worker).then(|| target.clone())
            }
            HullRenameTargetType::Parked { station, at } => self
                .sectors
                .as_deref()?
                .station(station)?
                .1
                .parked()
                .get(*at)
                .map(|_| target.clone()),
        }
    }

    /// Every hull the player owns, live or frozen, by its resolved target,
    /// with its name.
    pub fn names(&self) -> Vec<(HullRenameTargetType, String)> {
        let mut names: Vec<(HullRenameTargetType, String)> = self
            .roots
            .iter()
            .filter(|root| self.live_owned(root))
            .map(|(entity, name, ..)| {
                (
                    HullRenameTargetType::Live(entity),
                    name.map_or_else(String::new, ToString::to_string),
                )
            })
            .collect();
        let Some(sectors) = self.sectors.as_deref() else {
            return names;
        };
        let frozen_name = |body: Option<&str>| body.unwrap_or_default().to_string();
        for (station, ledger) in self.ledgers.as_deref().into_iter().flat_map(|l| l.iter()) {
            let ids = std::iter::once(station).chain(
                ledger
                    .workers
                    .iter()
                    .filter(|(_, record)| record.hire.is_none())
                    .map(|(id, _)| id),
            );
            for id in ids {
                if self.live_root(id).is_some() {
                    continue;
                }
                let key = id.to_string();
                let name = sectors
                    .station(&key)
                    .map(|(body, _)| body.name())
                    .or_else(|| sectors.ship(&key).map(|(body, _)| body.name()));
                if let Some(name) = name {
                    names.push((HullRenameTargetType::Body(id.clone()), frozen_name(name)));
                }
            }
        }
        for body in sectors.iter().flat_map(|(_, sector)| sector.bodies()) {
            let (FrozenBodyType::Station(station, _), Some(id)) = (body.body(), body.id()) else {
                continue;
            };
            for (at, hull) in station.parked().iter().enumerate() {
                names.push((
                    HullRenameTargetType::Parked {
                        station: id.to_string(),
                        at,
                    },
                    hull.name().to_string(),
                ));
            }
        }
        names
    }

    /// The name of `target` while the player owns it.
    pub fn name_of(&self, target: &HullRenameTargetType) -> Option<String> {
        let resolved = self.resolve(target)?;
        self.names()
            .into_iter()
            .find(|(each, _)| *each == resolved)
            .map(|(_, name)| name)
    }

    /// `text` as the new name of `target`, trimmed, by [`hull_name`] against
    /// the names of every other hull the player owns.
    ///
    /// # Errors
    ///
    /// [`HullNameRefusalType::NotYours`] for a hull that is not the
    /// player's, else the rule's refusal.
    pub fn check(
        &self,
        target: &HullRenameTargetType,
        text: &str,
    ) -> Result<String, HullNameRefusalType> {
        let resolved = self.resolve(target).ok_or(HullNameRefusalType::NotYours)?;
        let names = self.names();
        hull_name(
            text,
            names
                .iter()
                .filter(|(each, _)| *each != resolved)
                .map(|(_, name)| name.as_str()),
        )
    }

    /// The generated id of `resolved` when it is a station, for the chart.
    fn station_id(&self, resolved: &HullRenameTargetType) -> Option<GeneratedBodyId> {
        match resolved {
            HullRenameTargetType::Live(entity) => self
                .roots
                .get(*entity)
                .ok()
                .filter(|root| root.5)
                .and_then(|root| root.2.cloned()),
            HullRenameTargetType::Body(id) => self.own_station(id).then(|| id.clone()),
            HullRenameTargetType::Parked { .. } => None,
        }
    }
}

/// Register the command and its handler.
pub(crate) fn build(app: &mut App) {
    app.add_message::<HullRenameCommand>();
    // Before the books, which the save runs after: a rename lands in the
    // save of its frame.
    app.add_systems(Update, apply_hull_renames.before(StationLedgerSystems));
}

/// Apply each [`HullRenameCommand`] by the [`OwnedHulls::check`] rule. A
/// refused one changes nothing and logs a warning: the panes disable
/// Rename while it would be refused. A frozen record a cell job or a save
/// still shares takes the name on a later frame.
pub fn apply_hull_renames(
    mut messages: MessageReader<HullRenameCommand>,
    mut pending: Local<Vec<HullRenameCommand>>,
    mut set: ParamSet<(OwnedHulls, Query<&mut Name>, Option<ResMut<FrozenSectors>>)>,
    mut chart: Option<ResMut<Chart>>,
    mut commands: Commands,
) {
    let waiting = std::mem::take(&mut *pending);
    for command in waiting.into_iter().chain(messages.read().cloned()) {
        let planned = {
            let hulls = set.p0();
            hulls.check(&command.target, &command.name).map(|name| {
                let resolved = hulls
                    .resolve(&command.target)
                    .expect("a checked name names a hull of yours");
                let station = hulls.station_id(&resolved);
                (resolved, name, station)
            })
        };
        let (resolved, name, station) = match planned {
            Ok(planned) => planned,
            Err(refusal) => {
                warn!("hull names: {command:?} refused: {refusal:?}");
                continue;
            }
        };
        let applied = match &resolved {
            HullRenameTargetType::Live(entity) => {
                match set.p1().get_mut(*entity) {
                    Ok(mut shown) => shown.set(name.clone()),
                    Err(_) => {
                        commands.entity(*entity).insert(Name::new(name.clone()));
                    }
                }
                true
            }
            HullRenameTargetType::Body(id) => set.p2().is_some_and(|mut sectors| {
                sectors.rename_body(&id.to_string(), name.clone()).is_some()
            }),
            HullRenameTargetType::Parked { station, at } => set.p2().is_some_and(|mut sectors| {
                sectors
                    .station_mut(station)
                    .and_then(|record| record.rename_parked(*at, name.clone()))
                    .is_some()
            }),
        };
        if !applied {
            pending.push(command);
            continue;
        }
        if let (Some(chart), Some(station)) = (chart.as_deref_mut(), station.as_ref()) {
            chart.rename_station(station, &name);
        }
        info!("hull names: {resolved:?} is named '{name}'");
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use nova_events::prelude::SectorCoord;
    use nova_gameplay::prelude::{
        HireContract, PlayerFleetMarker, PlayerSpaceshipMarker, StationAssignment, WorkerRunType,
    };

    use super::*;
    use crate::station_ledger::{tests::frozen_cell, StationLedger};

    #[test]
    fn a_name_is_trimmed_and_holds_one_to_twenty_four_printable_characters() {
        let none: [&str; 0] = [];
        assert_eq!(hull_name("  Kestrel  ", none), Ok("Kestrel".to_string()));
        assert_eq!(hull_name("", none), Err(HullNameRefusalType::Empty));
        assert_eq!(hull_name("   ", none), Err(HullNameRefusalType::Empty));
        let longest = "x".repeat(HULL_NAME_MAX_CHARS);
        assert_eq!(hull_name(&longest, none), Ok(longest.clone()));
        assert_eq!(
            hull_name(&format!(" {longest} "), none),
            Ok(longest.clone()),
            "the limit counts the trimmed name"
        );
        assert_eq!(
            hull_name(&format!("{longest}x"), none),
            Err(HullNameRefusalType::TooLong)
        );
        assert_eq!(
            hull_name(&"\u{e9}".repeat(HULL_NAME_MAX_CHARS), none).map(|name| name.chars().count()),
            Ok(HULL_NAME_MAX_CHARS),
            "the limit counts characters, not bytes"
        );
        assert_eq!(
            hull_name("Kes\ttrel", none),
            Err(HullNameRefusalType::NotPrintable)
        );
    }

    #[test]
    fn a_name_another_hull_of_yours_carries_is_taken_in_any_case() {
        assert_eq!(
            hull_name("kestrel", ["Home", " KESTREL "]),
            Err(HullNameRefusalType::Taken)
        );
        assert_eq!(
            hull_name("Kestrel II", ["Home", "Kestrel"]),
            Ok("Kestrel II".to_string())
        );
    }

    fn id(stem: &str, index: u32) -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::new(0, 0, 0), stem, index)
    }

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Chart>();
        app.configure_sets(Update, StationLedgerSystems);
        build(&mut app);
        app
    }

    fn rename(app: &mut App, target: HullRenameTargetType, name: &str) {
        app.world_mut().write_message(HullRenameCommand {
            target,
            name: name.to_string(),
        });
        app.update();
    }

    fn name(app: &App, entity: Entity) -> String {
        app.world()
            .get::<Name>(entity)
            .unwrap()
            .as_str()
            .to_string()
    }

    /// A ship and a station of yours take a new name, trimmed; a name one
    /// of them carries is refused for the other in any case; a hired ship,
    /// a civilization's station and a stranger keep theirs.
    #[test]
    fn only_your_own_hulls_take_a_new_unique_name() {
        let mut app = app();
        let root = |app: &mut App, name: &str| {
            app.world_mut()
                .spawn((SpaceshipRootMarker, Name::new(name.to_string())))
                .id()
        };
        let ship = root(&mut app, "Hauler");
        app.world_mut().entity_mut(ship).insert(OwnedShipMarker);
        let flown = root(&mut app, "Tender");
        app.world_mut()
            .entity_mut(flown)
            .insert((PlayerSpaceshipMarker, FlownTerms(FlownTermsType::Own)));
        let station = root(&mut app, "Owned station");
        app.world_mut().entity_mut(station).insert((
            StationMarker,
            OwnedStationMarker,
            id("station", 0),
        ));
        let hired = root(&mut app, "Vessa escort");
        app.world_mut().entity_mut(hired).insert((
            PlayerFleetMarker,
            HireContract {
                fee_cr: 10,
                shift_seconds: 100.0,
                ends_at: 100.0,
                repeat: false,
            },
        ));
        let theirs = root(&mut app, "Vessa station");
        app.world_mut()
            .entity_mut(theirs)
            .insert((StationMarker, id("station", 1)));

        rename(&mut app, HullRenameTargetType::Live(ship), "  Kestrel ");
        rename(
            &mut app,
            HullRenameTargetType::Body(id("station", 0)),
            "Home",
        );
        rename(&mut app, HullRenameTargetType::Live(flown), "kestrel");
        rename(&mut app, HullRenameTargetType::Live(hired), "Mine now");
        rename(&mut app, HullRenameTargetType::Live(theirs), "Mine too");
        rename(&mut app, HullRenameTargetType::Live(flown), "Wren");

        assert_eq!(name(&app, ship), "Kestrel");
        assert_eq!(name(&app, station), "Home");
        assert_eq!(name(&app, flown), "Wren", "Kestrel was taken, Wren was not");
        assert_eq!(name(&app, hired), "Vessa escort");
        assert_eq!(name(&app, theirs), "Vessa station");
    }

    /// An owned station and its own worker standing frozen take a new name
    /// in their records; a hired worker on the books keeps its name.
    #[test]
    fn a_frozen_station_and_its_worker_take_a_new_name_in_their_records() {
        let mut app = app();
        let (station, own, hired) = (id("station", 0), id("worker", 0), id("worker", 1));
        let assignment = StationAssignment {
            station: station.clone(),
            run: WorkerRunType::Idle,
        };
        app.insert_resource(frozen_cell(
            &station,
            0,
            &[
                (own.clone(), assignment.clone()),
                (hired.clone(), assignment.clone()),
            ],
        ));
        let mut ledgers = StationLedgers::default();
        ledgers.open(station.clone(), StationLedger::open(0.0, BTreeMap::new()));
        ledgers.enlist(&station, own.clone());
        ledgers.enlist(&station, hired.clone());
        app.insert_resource(ledgers);
        let contract = HireContract {
            fee_cr: 10,
            shift_seconds: 100.0,
            ends_at: 100.0,
            repeat: false,
        };
        app.world_mut()
            .resource_mut::<StationLedgers>()
            .get_mut(&station)
            .unwrap()
            .workers
            .get_mut(&hired)
            .unwrap()
            .hire = Some(crate::station_ledger::WorkerHire {
            contract,
            from: assignment,
            market: None,
        });

        rename(
            &mut app,
            HullRenameTargetType::Body(station.clone()),
            "Far home",
        );
        rename(
            &mut app,
            HullRenameTargetType::Body(own.clone()),
            "Far home",
        );
        rename(&mut app, HullRenameTargetType::Body(own.clone()), "Digger");
        rename(
            &mut app,
            HullRenameTargetType::Body(hired.clone()),
            "Mine now",
        );

        let sectors = app.world().resource::<FrozenSectors>();
        let frozen = |id: &GeneratedBodyId| {
            let key = id.to_string();
            sectors
                .station(&key)
                .map(|(body, _)| body.name())
                .or_else(|| sectors.ship(&key).map(|(body, _)| body.name()))
                .flatten()
                .map(str::to_string)
        };
        assert_eq!(frozen(&station).as_deref(), Some("Far home"));
        assert_eq!(
            frozen(&own).as_deref(),
            Some("Digger"),
            "Far home was the station's"
        );
        assert_eq!(frozen(&hired), None, "a hire keeps its owner's name");
    }
}
