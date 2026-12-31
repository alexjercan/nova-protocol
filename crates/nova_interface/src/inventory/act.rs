//! The Inventory pane's moves: [`InventoryShips`], which resolves the player
//! ship, its docked partner, the partner's storage and the own ship holds
//! docked beside it, and the handlers that apply a confirmed action, a Take
//! credits and a Take all by the gameplay plan rules.
//!
//! Touch this module when changing how a confirmed move changes the holds,
//! the storage or the balances.

use std::collections::{BTreeMap, VecDeque};

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    prelude::*,
    ui_widgets::Activate,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::{
    CargoIntakeEjectionQueue, CargoIntakeSectionMarker, DockedShip, DockingConnection,
};
use nova_sound::prelude::*;
use nova_ui::prelude::{AmountChanged, VerbGate};

use super::{
    CreditTakeCommand, InventoryActionCommand, InventoryActionType, InventoryDraft,
    InventoryRuntime, InventorySideType, InventoryStoreType, PartnerTerms, TakeAllCommand,
};
use crate::price::ItemPriceType;

/// The player ship, the ship it is docked with, that partner's station storage
/// and the player's cargo intake, as the Inventory pane reads and moves them. One resolver for the panel, the
/// row click, the form and the action handler, so all four fail the same way
/// on a broken record.
#[derive(SystemParam)]
pub(crate) struct InventoryShips<'w, 's> {
    items: Res<'w, GameItems>,
    players: Query<'w, 's, (Entity, Option<&'static DockedShip>), With<PlayerSpaceshipMarker>>,
    connections: Query<'w, 's, &'static DockingConnection>,
    fleet: Query<'w, 's, (Entity, Option<&'static DockedShip>), With<OwnedShipMarker>>,
    station_roots: Query<'w, 's, (), With<StationMarker>>,
    /// The stations whose market does not deal in contraband.
    lawful: Query<'w, 's, (), With<LawfulStationMarker>>,
    ships: Query<
        'w,
        's,
        (
            Option<&'static Name>,
            &'static mut ShipInventory,
            Has<NeutralizedMarker>,
            Has<LootableShipMarker>,
            &'static mut ShipCredits,
            &'static mut ShipInventoryReports,
        ),
        With<SpaceshipRootMarker>,
    >,
    stations: Query<
        'w,
        's,
        (
            Has<DerelictShipMarker>,
            &'static mut StationStorage,
            Has<OwnedStationMarker>,
        ),
        With<StationMarker>,
    >,
    intakes: Query<
        'w,
        's,
        (
            Entity,
            &'static ChildOf,
            Option<&'static CargoIntakeEjectionQueue>,
        ),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    /// The content merge supplies pricing before an authored or generated market spawns.
    pricing: Option<Res<'w, GamePricingConsts>>,
    markets: Query<'w, 's, &'static TraderMarket>,
    authored_markets: Query<'w, 's, &'static AuthoredStationMarket>,
    station_prices: Query<'w, 's, &'static StationPriceMultiplier, With<StationMarker>>,
    /// The generated identity a hull's name reads by ([`ContactName`]).
    identities: Query<'w, 's, &'static HullIdentity>,
}

/// The own side and its docked partner ([`InventoryShips::pair`]), both
/// checked to carry a [`ShipInventory`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct InventoryPair {
    pub(crate) own: Entity,
    pub(crate) partner: Option<Entity>,
}

impl InventoryShips<'_, '_> {
    /// The loaded item catalog.
    pub(crate) fn items(&self) -> &GameItems {
        &self.items
    }

    /// The own side and its docked partner: the hull the player controls
    /// and the root it is docked with. `None` with no controlled hull, or
    /// more than one as the HUD treats it.
    ///
    /// # Panics
    ///
    /// On a controlled hull without its required [`ShipInventory`], or a
    /// docked one whose connection or partner inventory is missing: a broken
    /// record, not a state to draw a guess for.
    pub(crate) fn pair(&self) -> Option<InventoryPair> {
        self.ship_pair()
    }

    /// The own side's label: `Your ship`, or the station's name when the
    /// player controls a station.
    pub(crate) fn own_label(&self, pair: InventoryPair) -> String {
        if self.station_roots.contains(pair.own) {
            self.name_or(pair.own, "Station")
        } else {
            "Your ship".to_string()
        }
    }

    /// The controlled hull and its docked partner: the pair the hull's own
    /// work (craft, strip) reads.
    ///
    /// # Panics
    ///
    /// As [`Self::pair`].
    pub(crate) fn ship_pair(&self) -> Option<InventoryPair> {
        let (own, docked) = self.players.single().ok()?;
        assert!(
            self.ships.contains(own),
            "player ship {own:?} has no ShipInventory, which every ship root requires"
        );
        let partner = docked.map(|docked| {
            let connection = self.connections.get(docked.connection).unwrap_or_else(|_| {
                panic!(
                    "player ship {own:?} is docked through {:?}, which has no DockingConnection",
                    docked.connection
                )
            });
            assert!(
                connection.joins(own),
                "player ship {own:?} is docked through {:?}, which does not join it",
                docked.connection
            );
            let other = if connection.first_ship == own {
                connection.second_ship
            } else {
                connection.first_ship
            };
            assert!(
                self.ships.contains(other),
                "docked partner {other:?} is not a ship root with a ShipInventory"
            );
            other
        });
        Some(InventoryPair { own, partner })
    }

    /// A ship's [`ContactName`], `Faction / Ship` for a generated hull, or
    /// `fallback` for a ship that has neither.
    pub(crate) fn name_or(&self, ship: Entity, fallback: &str) -> String {
        ContactName::of(self.ship(ship).0, self.identities.get(ship).ok())
            .map_or_else(|| fallback.to_string(), |name| name.to_string())
    }

    /// The player's own ships whose holds the storage column lists, lowest
    /// entity first: the docked partner itself when it is one, else every own
    /// ship docked at the same station. Empty while undocked or docked with
    /// any other ship.
    ///
    /// An own ship is one marked [`OwnedShipMarker`]: a bought fleet escort
    /// or a hull the player flew before a buy or a board, parked at a
    /// station.
    pub(crate) fn own_holds(&self, pair: InventoryPair) -> Vec<Entity> {
        let Some(partner) = pair.partner else {
            return Vec::new();
        };
        if self.fleet.contains(partner) {
            return vec![partner];
        }
        if !self.station_roots.contains(partner) {
            return Vec::new();
        }
        let mut holds: Vec<Entity> = self
            .fleet
            .iter()
            .filter_map(|(ship, docked)| {
                let connection = self.connections.get(docked?.connection).ok()?;
                (ship != pair.own && connection.joins(partner) && self.ships.contains(ship))
                    .then_some(ship)
            })
            .collect();
        holds.sort();
        holds
    }

    /// The live cargo intake a jettison from `ship` leaves through, the lowest
    /// entity when there are several, with its waiting canisters, empty when
    /// none wait.
    pub(crate) fn intake(&self, ship: Entity) -> Option<(Entity, VecDeque<CargoCanister>)> {
        self.intakes
            .iter()
            .filter(|(_, child_of, _)| child_of.parent() == ship)
            .map(|(intake, _, waiting)| {
                (
                    intake,
                    waiting.map_or_else(VecDeque::new, |waiting| waiting.0.clone()),
                )
            })
            .min_by_key(|(intake, _)| *intake)
    }

    /// What the docked partner lets the player ship do; `None` while
    /// undocked. A living station offers Trade, unless the player owns it,
    /// and Storage; a dead one offers neither, as the Rebuild form reads.
    pub(crate) fn partner_terms(&self, pair: InventoryPair) -> Option<PartnerTerms> {
        let partner = pair.partner?;
        let lootable = self.ship(partner).2;
        let own = self.fleet.contains(partner);
        let holds = self.own_holds(pair);
        Some(match self.stations.get(partner) {
            Ok((derelict, _, owned)) => PartnerTerms {
                lootable,
                trades: !lootable && !owned && !derelict,
                stores: !derelict,
                owned,
                own,
                holds,
            },
            Err(_) => PartnerTerms {
                lootable,
                trades: !lootable && !own,
                stores: false,
                owned: own,
                own,
                holds,
            },
        })
    }

    /// Whether a Take from the docked partner's hold passes: it is lootable,
    /// or a station or ship the player owns.
    pub(crate) fn may_take(&self, pair: InventoryPair) -> bool {
        self.partner_terms(pair)
            .is_some_and(|terms| terms.lootable || terms.owned)
    }

    /// The docked partner's price for `item` and the factors that made it, or
    /// `None` while it does not trade. Stations and ships with scarcity
    /// targets price against their live holds. Partners without targets
    /// deal at reference.
    pub(crate) fn quote(&self, pair: InventoryPair, item: &ItemDesignId) -> Option<PriceQuote> {
        let partner = pair.partner?;
        self.partner_terms(pair)?.trades.then_some(())?;
        let design = self.items.design(item);
        let multiplier = self.price_multiplier(partner);
        let mut quote = match self.market_targets(partner) {
            Some(targets) => price(
                self.market_pricing(),
                design,
                targets,
                self.ship(partner).1.count(item),
            ),
            None => PriceQuote::reference(
                &self.pricing.as_deref().cloned().unwrap_or_default(),
                design,
            ),
        };
        quote.price = multiplier.apply(quote.price);
        quote.multiplier *= f64::from(f32::from(multiplier));
        Some(quote)
    }

    fn price_multiplier(&self, partner: Entity) -> StationPriceMultiplier {
        self.station_prices
            .get(partner)
            .copied()
            .unwrap_or_default()
    }

    /// What the docked partner deals `item` at for `trade`: its quote while
    /// it prices by scarcity targets, the reference at a trader with none,
    /// and the reference while it does not deal in the item.
    pub(crate) fn item_price(
        &self,
        pair: InventoryPair,
        item: &ItemDesignId,
        trade: ItemTradeType,
    ) -> ItemPriceType {
        if !self.deals_in(pair, item) {
            return ItemPriceType::Reference;
        }
        let scarcity = pair
            .partner
            .is_some_and(|partner| self.market_targets(partner).is_some());
        let multiplier = pair
            .partner
            .map_or(StationPriceMultiplier::NORMAL, |partner| {
                self.price_multiplier(partner)
            });
        match self.quote(pair, item) {
            Some(quote) if scarcity || !multiplier.is_normal() => {
                ItemPriceType::Quoted(trade, quote)
            }
            Some(_) => ItemPriceType::ReferenceTrade(trade, multiplier),
            None => ItemPriceType::Reference,
        }
    }

    fn market_pricing(&self) -> &GamePricingConsts {
        self.pricing
            .as_deref()
            .expect("markets require loaded pricing rules")
    }

    fn market_targets(&self, partner: Entity) -> Option<&BTreeMap<ItemDesignId, u32>> {
        self.authored_markets
            .get(partner)
            .ok()
            .map(|market| &market.0)
            .or_else(|| self.markets.get(partner).ok().map(|market| &market.target))
    }

    /// The partner's generated market affiliation, if it trades and belongs to a civilization.
    pub(crate) fn affiliated_market(&self, pair: InventoryPair) -> Option<&TraderMarket> {
        let partner = pair.partner?;
        self.partner_terms(pair)?.trades.then_some(())?;
        self.markets.get(partner).ok()
    }

    /// Whether the docked partner is a lawful station: its market does not
    /// deal in contraband ([`market_deals_in`]). False while undocked.
    pub(crate) fn lawful(&self, pair: InventoryPair) -> bool {
        pair.partner
            .is_some_and(|partner| self.lawful.contains(partner))
    }

    /// Whether the docked partner's market deals in `item`
    /// ([`market_deals_in`]): a lawful station's shows no price for a
    /// contraband item.
    pub(crate) fn deals_in(&self, pair: InventoryPair, item: &ItemDesignId) -> bool {
        market_deals_in(self.items.design(item), self.lawful(pair))
    }

    /// What [`plan_item_trade`] deals `item` at with the docked partner, or
    /// `None` while it does not trade: a station the player owns never
    /// trades, its stock moves by Give and Take.
    pub(crate) fn prices(
        &self,
        pair: InventoryPair,
        item: &ItemDesignId,
    ) -> Option<TradePriceType<'_>> {
        let partner = pair.partner?;
        self.partner_terms(pair)?.trades.then_some(())?;
        let design = self.items.design(item);
        match self.market_targets(partner) {
            Some(targets) => Some(TradePriceType::Scarcity {
                pricing: self.market_pricing(),
                design,
                targets,
                stock: self.ship(partner).1.count(item),
                multiplier: self.price_multiplier(partner),
            }),
            None => self
                .quote(pair, item)
                .map(|quote| TradePriceType::Market(quote.price)),
        }
    }

    /// The docked partner's storage while it is a living station, else
    /// `None`.
    pub(crate) fn storage(&self, pair: InventoryPair) -> Option<&StationStorage> {
        let partner = pair.partner?;
        self.partner_terms(pair)
            .filter(|terms| terms.stores)
            .and_then(|_| self.stations.get(partner).ok())
            .map(|(_, storage, _)| storage)
    }

    /// The player's Storage at a resolved Refit site, including self-refit.
    pub(crate) fn place_storage(&self, site: Entity) -> Option<&StationStorage> {
        self.stations.get(site).ok().map(|(_, storage, _)| storage)
    }

    /// Every stack one side shows, or `None` for a partner or a storage that
    /// is not there.
    pub(crate) fn side_stacks(
        &self,
        pair: InventoryPair,
        side: &InventorySideType,
    ) -> Option<Vec<(ItemDesignId, u32)>> {
        let collect = |stacks: &mut dyn Iterator<Item = (&ItemDesignId, u32)>| {
            stacks
                .map(|(item, count)| (item.clone(), count))
                .collect::<Vec<_>>()
        };
        match *side {
            InventorySideType::Own => Some(collect(&mut self.ship(pair.own).1.stacks())),
            InventorySideType::Partner => pair
                .partner
                .map(|partner| collect(&mut self.ship(partner).1.stacks())),
            InventorySideType::Storage => self
                .storage(pair)
                .map(|storage| collect(&mut storage.stacks())),
            InventorySideType::Hold(ship) => self
                .own_holds(pair)
                .contains(&ship)
                .then(|| collect(&mut self.ship(ship).1.stacks())),
            // A station the player owns and is not docked at reads through
            // `OwnedStocks`, live or frozen.
            InventorySideType::Station(_) => None,
        }
    }

    /// A resolved ship's name, inventory, whether a docked ship may Take from
    /// it (it is neutralized or carries [`LootableShipMarker`]; otherwise it
    /// trades), and its credits.
    pub(crate) fn ship(&self, ship: Entity) -> (Option<&Name>, &ShipInventory, bool, u32) {
        let (name, inventory, neutralized, lootable, credits, _) = self
            .ships
            .get(ship)
            .expect("InventoryShips::pair checked every ship it names");
        (name, inventory, neutralized || lootable, credits.0)
    }

    /// The Take all of `partner`'s hold and balance into `own`'s, by the
    /// [`plan_loot_take`] rule. A dead station's storage, the player's own
    /// stored items, joins the loot after the hold; a living station's never
    /// does, lootable or not.
    ///
    /// # Panics
    ///
    /// On a station root without [`StationStorage`]: every station spawns and
    /// thaws with one, so the record is broken.
    pub(crate) fn loot(&self, items: &GameItems, own: Entity, partner: Entity) -> LootTake {
        let (_, hold, _, own_cr) = self.ship(own);
        let (_, theirs, lootable, partner_cr) = self.ship(partner);
        let storage = self.station_roots.contains(partner).then(|| {
            let (derelict, storage, _) = self
                .stations
                .get(partner)
                .expect("a station root carries StationStorage");
            (lootable && derelict).then_some(storage)
        });
        plan_loot_take(items, hold, own_cr, theirs, partner_cr, storage.flatten())
    }

    /// The hold and report queue of `ship`, to write.
    ///
    /// # Panics
    ///
    /// On an entity that is not a ship root: callers pass a root they
    /// resolved.
    pub(crate) fn hold_mut(
        &mut self,
        ship: Entity,
    ) -> (Mut<'_, ShipInventory>, Mut<'_, ShipInventoryReports>) {
        let (_, hold, _, _, _, reports) = self
            .ships
            .get_mut(ship)
            .expect("InventoryShips::hold_mut takes a resolved ship root");
        (hold, reports)
    }

    /// The balance and report queue of `ship`, to write.
    ///
    /// # Panics
    ///
    /// On an entity that is not a ship root: callers pass a root they
    /// resolved.
    pub(crate) fn credits_mut(
        &mut self,
        ship: Entity,
    ) -> (Mut<'_, ShipCredits>, Mut<'_, ShipInventoryReports>) {
        let (_, _, _, _, credits, reports) = self
            .ships
            .get_mut(ship)
            .expect("InventoryShips::credits_mut takes a resolved ship root");
        (credits, reports)
    }

    /// The storage of station `station`, to write.
    ///
    /// # Panics
    ///
    /// On an entity that is not a station root: callers pass the partner
    /// [`storage`](Self::storage) resolved.
    pub(crate) fn storage_mut(&mut self, station: Entity) -> Mut<'_, StationStorage> {
        let (_, storage, _) = self
            .stations
            .get_mut(station)
            .expect("InventoryShips::storage_mut takes a resolved station root");
        storage
    }
}

/// Play one interface cue, if the sound bank has loaded.
pub(crate) fn play_cue(
    commands: &mut Commands,
    bank: Option<&SoundBank<UiSfx>>,
    cue: UiSfx,
    category: SoundCategoryType,
) {
    if let Some(bank) = bank {
        commands.trigger(PlaySound::ui(bank.get(cue), category));
    }
}

/// Take a move of the draft's amount row as the open draft's quantity. The
/// row clamps it from one to the source stock, and the kit row ticks.
pub(crate) fn on_inventory_draft_amount(
    changed: On<AmountChanged>,
    mut runtime: ResMut<InventoryRuntime>,
) {
    let Some(draft) = runtime.draft.as_mut() else {
        return;
    };
    if draft.quantity != changed.value {
        draft.quantity = changed.value;
    }
}

/// Send the open draft to [`apply_inventory_action_commands`]. With none
/// open, or with Confirm disabled, nothing happens. The button widget drops a pointer or key press on a
/// disabled Confirm; this guard reads the gate, so it also drops an
/// `Activate` triggered directly or in the frame the gate closed.
pub(crate) fn confirm_inventory_draft(
    activate: On<Activate>,
    q_gate: Query<&VerbGate>,
    runtime: Res<InventoryRuntime>,
    mut actions: MessageWriter<InventoryActionCommand>,
) {
    if q_gate
        .get(activate.entity)
        .is_ok_and(|gate| *gate != VerbGate::Ready)
    {
        return;
    }
    if let Some(draft) = runtime.draft.clone() {
        actions.write(InventoryActionCommand {
            action: draft.action,
            item: draft.item,
            quantity: draft.quantity,
        });
    }
}

/// Apply each confirmed [`InventoryActionCommand`]: a Take or Give between the
/// player ship and its docked partner by the [`plan_item_transfer`] rule, a
/// Buy or Sell with a trading partner by the [`plan_item_trade`] rule, a Store
/// or Withdraw with a living station's storage by the [`plan_item_storage`]
/// rule, a Jettison through the player's cargo intake by the [`plan_item_jettison`]
/// rule. The pane writes no result line: the rows, the balances and the
/// closed form show a move, and the open form a refusal.
///
/// A move removes from the source and adds to the target in this one run; a
/// trade moves the price from the buyer's credits to the seller's in the same
/// run. A jettison removes the whole quantity from the player ship and queues its
/// canisters on the intake's [`CargoIntakeEjectionQueue`] in this one run; the
/// intake drops them one at a time while the world runs and its door is open.
/// Either closes the draft and clicks. A refusal changes no inventory, keeps
/// the draft open so the quantity can change, and buzzes.
/// Each command reads the state the previous one left. With no player ship, or
/// more than one, the commands are dropped, as the panel draws nothing then.
pub(crate) fn apply_inventory_action_commands(
    mut actions: MessageReader<InventoryActionCommand>,
    mut ships: InventoryShips,
    items: Res<GameItems>,
    mut runtime: ResMut<InventoryRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Some(pair) = ships.pair() else {
        actions.clear();
        return;
    };
    // Deferred inserts are not visible to the next command in this pass.
    let mut pending = BTreeMap::new();
    for command in actions.read() {
        let action = command.action;
        let result = match (action.transfer(), action.trade(), action.storage()) {
            (Some(transfer), ..) => transfer_items(
                &items,
                &mut ships,
                pair,
                transfer,
                command.clone(),
                &mut commands,
            ),
            (None, Some(trade), _) => trade_items(
                &items,
                &mut ships,
                pair,
                trade,
                &command.item,
                command.quantity,
            )
            .map(|_| ())
            .map_err(|refusal| format!("{refusal:?}")),
            (None, None, Some((direction, InventoryStoreType::Station))) => {
                store_items(&items, &mut ships, pair, direction, command.clone())
            }
            (None, None, Some((direction, InventoryStoreType::Ship(ship)))) => {
                hold_items(&items, &mut ships, pair, direction, ship, command.clone())
            }
            (None, None, None) => jettison_items(
                &items,
                &mut ships,
                pair,
                command.clone(),
                &mut pending,
                &mut commands,
            ),
        };
        let (cue, category) = match result {
            Ok(()) => {
                runtime.draft = None;
                (UiSfx::MenuSelect, SoundCategoryType::UiClick)
            }
            Err(why) => {
                debug!("inventory: {action:?} of {} refused: {why}", command.item);
                (UiSfx::EditorDeny, SoundCategoryType::UiError)
            }
        };
        play_cue(&mut commands, bank.as_deref(), cue, category);
    }
}

/// Apply each confirmed [`CreditTakeCommand`]: move the docked partner's
/// whole credit balance into the player ship's by the [`plan_credit_take`]
/// rule, leaving the partner at zero, or refuse with no change. The two
/// balances show the result.
/// Each command reads the balance the previous one left, so a second command
/// against an already-zeroed partner refuses as a repeat. With no docked
/// partner the commands are dropped, as the panel offers no such button then.
pub(crate) fn apply_credit_take_commands(
    mut actions: MessageReader<CreditTakeCommand>,
    mut ships: InventoryShips,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Some(pair) = ships.pair() else {
        actions.clear();
        return;
    };
    let Some(partner) = pair.partner else {
        actions.clear();
        return;
    };
    for _ in actions.read() {
        let (cue, category) = match take_credits(&mut ships, pair.own, partner) {
            Ok(_) => (UiSfx::MenuSelect, SoundCategoryType::UiClick),
            Err(refusal) => {
                debug!("inventory: credit take refused: {refusal:?}");
                (UiSfx::EditorDeny, SoundCategoryType::UiError)
            }
        };
        play_cue(&mut commands, bank.as_deref(), cue, category);
    }
}

/// Move `partner`'s whole credit balance into `own`'s by the
/// [`plan_credit_take`] rule, leaving the partner at zero, and return the
/// amount; a refusal changes nothing.
fn take_credits(
    ships: &mut InventoryShips,
    own: Entity,
    partner: Entity,
) -> Result<u32, CreditTakeRefusalType> {
    let (_, _, _, own_cr) = ships.ship(own);
    let (_, _, eligible, partner_cr) = ships.ship(partner);
    let amount = plan_credit_take(eligible, own_cr, partner_cr)?;
    let [(_, _, _, _, mut own_cr, mut own_reports), (_, _, _, _, mut partner_cr, mut partner_reports)] =
        ships
            .ships
            .get_many_mut([own, partner])
            .expect("InventoryShips::pair checked both ships, and a ship does not dock with itself");
    let taken_cr = own_cr.0 + amount;
    own_reports.change_credits(&mut own_cr, taken_cr, CreditChangeCauseType::Take);
    partner_reports.change_credits(&mut partner_cr, 0, CreditChangeCauseType::Take);
    Ok(amount)
}

/// Apply each [`TakeAllCommand`]: take every stack the docked partner holds,
/// as much of each as the player's hold has room for, through the same
/// [`plan_item_transfer`] Take a Confirm runs, then its credits by
/// [`plan_credit_take`]. What stayed stays listed in the partner's column.
/// A command that moves nothing refuses and buzzes: the partner is not
/// neutralized or lootable, holds nothing, or the hold has no room for any of
/// it, when the button is disabled. With no docked partner the commands are
/// dropped, as the panel offers no such button then.
pub(crate) fn apply_take_all_commands(
    mut actions: MessageReader<TakeAllCommand>,
    mut ships: InventoryShips,
    items: Res<GameItems>,
    mut runtime: ResMut<InventoryRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Some(pair) = ships.pair() else {
        actions.clear();
        return;
    };
    let Some(partner) = pair.partner else {
        actions.clear();
        return;
    };
    for _ in actions.read() {
        let (cue, category) = match take_all(&items, &mut ships, pair, partner, &mut commands) {
            Ok(()) => {
                runtime.draft = None;
                (UiSfx::MenuSelect, SoundCategoryType::UiClick)
            }
            Err(why) => {
                debug!("inventory: take all refused: {why}");
                (UiSfx::EditorDeny, SoundCategoryType::UiError)
            }
        };
        play_cue(&mut commands, bank.as_deref(), cue, category);
    }
}

/// Take what fits of every stack `partner` holds, a dead station's storage
/// after its hold, then its credits, by the [`plan_loot_take`] rule, or name
/// for the log why nothing moved.
fn take_all(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    partner: Entity,
    commands: &mut Commands,
) -> Result<(), &'static str> {
    let (_, _, lootable, _) = ships.ship(partner);
    if !lootable {
        return Err("not lootable");
    }
    let loot = ships.loot(items, pair.own, partner);
    if loot.is_empty() && loot.is_whole() {
        return Err("holds nothing");
    }
    if loot.is_empty() {
        return Err("no room");
    }
    take_loot(items, ships, pair, partner, &loot, commands);
    Ok(())
}

/// Move a planned [`LootTake`] from `partner` into the player ship: the hold
/// part of each taken stack through the Take path a Confirm runs, which
/// raises its [`ItemsTransferred`], the stored
/// part out of the dead station's storage with one
/// [`ShipInventoryReport::Withdrawn`] per stack, then the credits.
///
/// # Panics
///
/// On a take the transfer or credit rule refuses, or a stored part past the
/// storage or the room: `loot` was planned from these holds this frame, with
/// the partner checked lootable.
pub(crate) fn take_loot(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    partner: Entity,
    loot: &LootTake,
    commands: &mut Commands,
) {
    for (item, &count) in &loot.taken {
        let stored = loot.taken_stored.get(item).copied().unwrap_or(0);
        if count > stored {
            let command = InventoryActionCommand {
                action: InventoryActionType::Take,
                item: item.clone(),
                quantity: count - stored,
            };
            transfer_items(
                items,
                ships,
                pair,
                ItemTransferType::Take,
                command,
                commands,
            )
            .expect("a Take of what fits passes the transfer rule");
        }
        if stored > 0 {
            let (_, mut own, _, _, _, mut reports) = ships
                .ships
                .get_mut(pair.own)
                .expect("InventoryShips::pair checked the player ship");
            let (_, mut storage, _) = ships
                .stations
                .get_mut(partner)
                .expect("a stored take was planned from a station's storage");
            storage.remove(item, stored);
            own.add(items, item, stored);
            reports.0.push(ShipInventoryReport::Withdrawn {
                station: partner,
                item: item.clone(),
                count: stored,
            });
        }
    }
    if loot.taken_cr > 0 {
        take_credits(ships, pair.own, partner)
            .expect("a planned credit take passes the credit rule");
    }
}

/// Stacks and credits as one list, for the strip log: `2 Hull plate and 50 cr`.
pub(crate) fn loot_text(
    items: &GameItems,
    stacks: &BTreeMap<ItemDesignId, u32>,
    credits_cr: u32,
) -> String {
    let mut parts: Vec<String> = stacks
        .iter()
        .map(|(item, count)| format!("{count} {}", items.design(item).name))
        .collect();
    if credits_cr > 0 {
        parts.push(cr_text(credits_cr));
    }
    list_text(&parts)
}

/// `a`, `a and b`, or `a, b and c`.
fn list_text(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Move one command's items and raise [`ItemsTransferred`], or name for the
/// log why not.
fn transfer_items(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    transfer: ItemTransferType,
    command: InventoryActionCommand,
    commands: &mut Commands,
) -> Result<(), String> {
    let Some(partner) = pair.partner else {
        return Err("not docked".to_string());
    };
    let InventoryActionCommand { item, quantity, .. } = command;
    let (source, target) = match transfer {
        ItemTransferType::Take => (partner, pair.own),
        ItemTransferType::Give => (pair.own, partner),
    };
    let eligible = ships.may_take(pair);
    let (_, own, ..) = ships.ship(pair.own);
    let (_, theirs, ..) = ships.ship(partner);
    let moved = plan_item_transfer(
        items,
        transfer,
        eligible,
        &item,
        Some(quantity),
        own,
        theirs,
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    let [(_, mut from, ..), (_, mut to, ..)] = ships
        .ships
        .get_many_mut([source, target])
        .expect("InventoryShips::pair checked both ships, and a ship does not dock with itself");
    from.remove(&item, moved);
    to.add(items, &item, moved);
    commands.trigger(ItemsTransferred {
        partner,
        transfer,
        item,
        count: moved,
    });
    Ok(())
}

/// What an allowed trade moved: the units and the credits paid for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeDone {
    /// Units moved from the seller's hold to the buyer's.
    pub count: u32,
    /// Credits moved from the buyer to the seller.
    pub price_cr: u32,
}

/// Why a trade changed nothing. Every refusal is decided before the first
/// write, so a refused trade leaves both holds and both balances as they
/// were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TradeRefusalType {
    /// The item catalog is not loaded, or no single hull is controlled: no
    /// world runs.
    NoWorld,
    /// The controlled hull is not docked.
    NotDocked,
    /// The seller's list shows no item of the name a trade named
    /// ([`listed_goods`]).
    NotListed,
    /// A trade rule refuses ([`plan_item_trade`]).
    Trade(ItemTradeRefusalType),
}

/// One item of the docked trader's market: an item either side holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketRowView {
    /// The item's name, as the Inventory pane lists it.
    pub item: String,
    /// What the trader holds.
    pub trader_count: u32,
    /// What the player's hold holds.
    pub own_count: u32,
    /// Credits a Buy pays for one unit; `None` while the market does not
    /// deal in the item.
    pub ask_cr: Option<u32>,
    /// Credits a Sell earns for one unit; `None` while the market does not
    /// deal in the item.
    pub bid_cr: Option<u32>,
}

/// The docked trader's market as the Inventory pane deals it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketView {
    /// The trader's name, as the Target list heads it.
    pub trader: String,
    /// The trader's balance.
    pub trader_cr: u32,
    /// The player's balance.
    pub own_cr: u32,
    /// Every item either side holds, by name.
    pub rows: Vec<MarketRowView>,
}

/// The docked trader's market now: both holds, both balances and the
/// prices the trade rule deals at ([`InventoryShips::quote`]).
pub fn market_view(world: &mut World) -> Result<MarketView, TradeRefusalType> {
    world
        .run_system_once(|ships: InventoryShips| {
            let pair = ships.pair().ok_or(TradeRefusalType::NoWorld)?;
            let partner = pair.partner.ok_or(TradeRefusalType::NotDocked)?;
            if !ships.partner_terms(pair).is_some_and(|terms| terms.trades) {
                return Err(TradeRefusalType::Trade(ItemTradeRefusalType::NotTrader));
            }
            let (_, own, _, own_cr) = ships.ship(pair.own);
            let (_, theirs, _, trader_cr) = ships.ship(partner);
            let mut ids: Vec<&ItemDesignId> = own
                .stacks()
                .chain(theirs.stacks())
                .map(|(item, _)| item)
                .collect();
            ids.sort();
            ids.dedup();
            let mut rows: Vec<MarketRowView> = ids
                .into_iter()
                .map(|item| {
                    let quote = ships
                        .deals_in(pair, item)
                        .then(|| ships.quote(pair, item))
                        .flatten();
                    MarketRowView {
                        item: ships.items().design(item).name.clone(),
                        trader_count: theirs.count(item),
                        own_count: own.count(item),
                        ask_cr: quote.as_ref().map(|quote| quote.price.ask_cr),
                        bid_cr: quote.as_ref().map(|quote| quote.price.bid_cr),
                    }
                })
                .collect();
            rows.sort_by(|left, right| left.item.cmp(&right.item));
            Ok(MarketView {
                trader: ships.name_or(partner, "Docked"),
                trader_cr,
                own_cr,
                rows,
            })
        })
        .unwrap_or(Err(TradeRefusalType::NoWorld))
}

/// The item named `name` (any case) on the seller's list of a `trade`: the
/// docked partner's hold for a Buy, the player's for a Sell. A name the
/// list does not show refuses as [`TradeRefusalType::NotListed`].
pub fn listed_goods(
    world: &mut World,
    trade: ItemTradeType,
    name: &str,
) -> Result<ItemDesignId, TradeRefusalType> {
    world
        .run_system_once_with(
            |In((trade, name)): In<(ItemTradeType, String)>, ships: InventoryShips| {
                let pair = ships.pair().ok_or(TradeRefusalType::NoWorld)?;
                let partner = pair.partner.ok_or(TradeRefusalType::NotDocked)?;
                let seller = match trade {
                    ItemTradeType::Buy => partner,
                    ItemTradeType::Sell => pair.own,
                };
                ships
                    .ship(seller)
                    .1
                    .stacks()
                    .find(|(item, _)| {
                        ships
                            .items()
                            .design(item)
                            .name
                            .eq_ignore_ascii_case(name.trim())
                    })
                    .map(|(item, _)| item.clone())
                    .ok_or(TradeRefusalType::NotListed)
            },
            (trade, name.to_string()),
        )
        .unwrap_or(Err(TradeRefusalType::NoWorld))
}

/// One sentence that says why a `trade` refused and what to do.
pub fn trade_refusal_reason(trade: ItemTradeType, refusal: &TradeRefusalType) -> String {
    let buy = trade == ItemTradeType::Buy;
    match refusal {
        TradeRefusalType::NoWorld => "No run is loaded".to_string(),
        TradeRefusalType::NotDocked => "Dock at a trader first".to_string(),
        TradeRefusalType::NotListed if buy => "The trader has no item of that name".to_string(),
        TradeRefusalType::NotListed => "Your hold has no item of that name".to_string(),
        TradeRefusalType::Trade(refusal) => match refusal {
            ItemTradeRefusalType::NotTrader => "The docked partner does not trade".to_string(),
            ItemTradeRefusalType::NotDealt => "This market does not deal in it".to_string(),
            ItemTradeRefusalType::NoQuantity => "Name a whole count".to_string(),
            ItemTradeRefusalType::ZeroQuantity => "Name a count above zero".to_string(),
            ItemTradeRefusalType::ZeroCredits => {
                "Too few to earn a credit; sell more at once".to_string()
            }
            ItemTradeRefusalType::Short { held } if buy => {
                format!("The trader holds only {held}")
            }
            ItemTradeRefusalType::Short { held } => format!("You hold only {held}"),
            ItemTradeRefusalType::NoRoom { free_g } if buy => {
                format!("Your hold has room for {}", kg_text(u64::from(*free_g)))
            }
            ItemTradeRefusalType::NoRoom { free_g } => format!(
                "The trader's hold has room for {}",
                kg_text(u64::from(*free_g))
            ),
            ItemTradeRefusalType::NoCredits { credits } if buy => format!(
                "You have {} cr, short of the price",
                cr_digits(u64::from(*credits))
            ),
            ItemTradeRefusalType::NoCredits { credits } => format!(
                "The trader has {} cr, short of the price",
                cr_digits(u64::from(*credits))
            ),
            ItemTradeRefusalType::CreditOverflow if buy => {
                "The trader's balance is full".to_string()
            }
            ItemTradeRefusalType::CreditOverflow => "Your balance is full".to_string(),
        },
    }
}

/// Trade `quantity` of `item` with the docked partner now, through the
/// function the Inventory pane's Buy and Sell confirm runs, at the price the
/// partner quotes now: a quote read earlier is not trusted. Answers what
/// moved, or why nothing did. The trade is reported on the player's hull
/// ([`ShipInventoryReport::Traded`]), as a pane trade is.
pub fn run_trade(
    world: &mut World,
    trade: ItemTradeType,
    item: &ItemDesignId,
    quantity: u32,
) -> Result<TradeDone, TradeRefusalType> {
    world
        .run_system_once_with(
            |In((trade, item, quantity)): In<(ItemTradeType, ItemDesignId, u32)>,
             items: Res<GameItems>,
             mut ships: InventoryShips| {
                let pair = ships.pair().ok_or(TradeRefusalType::NoWorld)?;
                trade_items(&items, &mut ships, pair, trade, &item, quantity)
            },
            (trade, item.clone(), quantity),
        )
        .unwrap_or(Err(TradeRefusalType::NoWorld))
}

/// Trade `quantity` of `item` for credits with the docked partner by the
/// [`plan_item_trade`] rule, or answer why not.
fn trade_items(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    trade: ItemTradeType,
    item: &ItemDesignId,
    quantity: u32,
) -> Result<TradeDone, TradeRefusalType> {
    let Some(partner) = pair.partner else {
        return Err(TradeRefusalType::NotDocked);
    };
    let (seller, buyer) = match trade {
        ItemTradeType::Buy => (partner, pair.own),
        ItemTradeType::Sell => (pair.own, partner),
    };
    let prices = ships.prices(pair, item);
    let lawful = ships.lawful(pair);
    let (_, own, _, own_cr) = ships.ship(pair.own);
    let (_, theirs, _, partner_cr) = ships.ship(partner);
    let planned = plan_item_trade(
        items,
        trade,
        prices,
        lawful,
        item,
        Some(quantity),
        own,
        own_cr,
        theirs,
        partner_cr,
    )
    .map_err(TradeRefusalType::Trade)?;
    let [(_, mut from, _, _, mut from_cr, mut from_reports), (_, mut to, _, _, mut to_cr, mut to_reports)] =
        ships
            .ships
            .get_many_mut([seller, buyer])
            .expect("InventoryShips::pair checked both ships, and a ship does not dock with itself");
    from.remove(item, planned.count);
    to.add(items, item, planned.count);
    let paid_cr = to_cr.0 - planned.price_cr;
    let earned_cr = from_cr.0 + planned.price_cr;
    to_reports.change_credits(&mut to_cr, paid_cr, CreditChangeCauseType::Trade);
    from_reports.change_credits(&mut from_cr, earned_cr, CreditChangeCauseType::Trade);
    // The trade is reported on the ship that traded, whichever side it sold
    // from, so the tracker always finds the player under `other_id`.
    let own_reports = match trade {
        ItemTradeType::Buy => &mut to_reports,
        ItemTradeType::Sell => &mut from_reports,
    };
    own_reports.0.push(ShipInventoryReport::Traded {
        partner,
        trade,
        item: item.clone(),
        count: planned.count,
        price_cr: planned.price_cr,
    });
    Ok(TradeDone {
        count: planned.count,
        price_cr: planned.price_cr,
    })
}

/// Store one command's items in the docked station's storage, or withdraw
/// them from it, or name for the log why not. No credits move. The move is reported on the player ship as
/// [`ShipInventoryReport::Stored`] or [`ShipInventoryReport::Withdrawn`].
fn store_items(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    direction: ItemStorageType,
    command: InventoryActionCommand,
) -> Result<(), String> {
    let InventoryActionCommand { item, quantity, .. } = command;
    let (_, own, ..) = ships.ship(pair.own);
    let moved = plan_item_storage(
        items,
        direction,
        pair.partner.is_some(),
        ships.storage(pair),
        &item,
        Some(quantity),
        own,
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    let station = pair
        .partner
        .expect("plan_item_storage refuses an undocked ship");
    let (_, mut own, _, _, _, mut reports) = ships
        .ships
        .get_mut(pair.own)
        .expect("InventoryShips::pair checked the player ship");
    let (_, mut storage, _) = ships
        .stations
        .get_mut(station)
        .expect("plan_item_storage refuses a partner without station storage");
    match direction {
        ItemStorageType::Store => {
            own.remove(&item, moved);
            storage.add(items, &item, moved);
            reports.0.push(ShipInventoryReport::Stored {
                station,
                item: item.clone(),
                count: moved,
            });
        }
        ItemStorageType::Withdraw => {
            storage.remove(&item, moved);
            own.add(items, &item, moved);
            reports.0.push(ShipInventoryReport::Withdrawn {
                station,
                item: item.clone(),
                count: moved,
            });
        }
    }
    Ok(())
}

/// Store one command's items in an own ship's hold, or withdraw them from it,
/// or name for the log why not, by the [`plan_item_transfer`] rule: a Store
/// is a Give to that ship and a Withdraw a Take from it, always allowed from
/// an own ship. No credits move and nothing is reported: a hold is not a
/// station's storage.
fn hold_items(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    direction: ItemStorageType,
    ship: Entity,
    command: InventoryActionCommand,
) -> Result<(), String> {
    if !ships.own_holds(pair).contains(&ship) {
        return Err("the hold's ship is not docked here".to_string());
    }
    let InventoryActionCommand { item, quantity, .. } = command;
    let (transfer, source, target) = match direction {
        ItemStorageType::Store => (ItemTransferType::Give, pair.own, ship),
        ItemStorageType::Withdraw => (ItemTransferType::Take, ship, pair.own),
    };
    let (_, own, ..) = ships.ship(pair.own);
    let (_, hold, ..) = ships.ship(ship);
    let moved = plan_item_transfer(items, transfer, true, &item, Some(quantity), own, hold)
        .map_err(|refusal| format!("{refusal:?}"))?;
    let [(_, mut from, ..), (_, mut to, ..)] = ships
        .ships
        .get_many_mut([source, target])
        .expect("own_holds names a ship root other than the player ship");
    from.remove(&item, moved);
    to.add(items, &item, moved);
    Ok(())
}

/// Queue one command's items on the player's cargo intake as canisters, or
/// name for the log why not. `pending` tracks deferred queues.
fn jettison_items(
    items: &GameItems,
    ships: &mut InventoryShips,
    pair: InventoryPair,
    command: InventoryActionCommand,
    pending: &mut BTreeMap<Entity, VecDeque<CargoCanister>>,
    commands: &mut Commands,
) -> Result<(), String> {
    let InventoryActionCommand { item, quantity, .. } = command;
    let intake = ships.intake(pair.own);
    let tail = intake
        .as_ref()
        .and_then(|(entity, waiting)| pending.get(entity).unwrap_or(waiting).back());
    let (_, own, ..) = ships.ship(pair.own);
    let jettison = plan_item_jettison(
        items,
        pair.partner.is_some(),
        intake.is_some(),
        tail,
        &item,
        Some(quantity),
        own,
    )
    .map_err(|refusal| format!("{refusal:?}"))?;
    let (intake, waiting) = intake.expect("plan_item_jettison refuses a ship with no intake");
    let (_, mut own, ..) = ships
        .ships
        .get_mut(pair.own)
        .expect("InventoryShips::pair checked the player ship");
    own.remove(&item, jettison.count);
    let mut queue = pending.remove(&intake).unwrap_or(waiting);
    if jettison.merged > 0 {
        queue
            .back_mut()
            .expect("plan_item_jettison merges only into a waiting canister")
            .add(items, &item, jettison.merged);
    }
    queue.extend(jettison.canisters);
    commands
        .entity(intake)
        .insert(CargoIntakeEjectionQueue(queue.clone()));
    pending.insert(intake, queue);
    Ok(())
}

/// The open draft as the detail panel draws it: what the source holds,
/// what a trade moves in credits, and what keeps the verb from moving it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DraftCheck {
    /// What the source holds of the item.
    pub(crate) have: u32,
    /// What a Buy or Sell moves in credits, while the partner deals in the
    /// item.
    pub(crate) price_cr: Option<u64>,
    /// The price `price_cr` starts from, while the partner deals in the item
    /// at a market price: the credits of one unit now, and whether each
    /// further unit is priced at the stock the units before it leave
    /// ([`TradePriceType::Scarcity`]).
    pub(crate) unit_price: Option<(u32, bool)>,
    /// What keeps the verb from moving it, or `None` while it would move.
    pub(crate) block: Option<DraftBlockType>,
}

impl InventoryShips<'_, '_> {
    /// What the source of `draft` holds of its item.
    pub(crate) fn source_count(&self, pair: InventoryPair, draft: &InventoryDraft) -> u32 {
        match draft.action {
            InventoryActionType::Take | InventoryActionType::Buy => pair
                .partner
                .map_or(0, |partner| self.ship(partner).1.count(&draft.item)),
            InventoryActionType::Give
            | InventoryActionType::Sell
            | InventoryActionType::Jettison
            | InventoryActionType::Store(_) => self.ship(pair.own).1.count(&draft.item),
            InventoryActionType::Withdraw(InventoryStoreType::Station) => self
                .storage(pair)
                .map_or(0, |storage| storage.count(&draft.item)),
            InventoryActionType::Withdraw(InventoryStoreType::Ship(ship)) => {
                if self.own_holds(pair).contains(&ship) {
                    self.ship(ship).1.count(&draft.item)
                } else {
                    0
                }
            }
        }
    }

    /// The most of `draft`'s item its action moves now: the largest
    /// quantity, up to the source's stock, that [`Self::check_draft`]
    /// passes; zero when none does. A row's Shift+click moves it.
    ///
    /// Every refusal but [`DraftBlockType::ZeroCredits`] bounds the quantity
    /// from above, and a Sell is refused for paying nothing before any of
    /// them, so the quantities that pass or pay nothing form one run from
    /// one. A binary search finds the run's end in about log2(stock) checks,
    /// and that end must pass.
    pub(crate) fn most_quantity(&self, pair: InventoryPair, draft: &InventoryDraft) -> u32 {
        let check = |quantity: u32| {
            let draft = InventoryDraft {
                quantity,
                ..draft.clone()
            };
            self.check_draft(pair, &draft).block
        };
        // `low` is in the run (zero stands for none); `high + 1` is not.
        let (mut low, mut high) = (0, self.source_count(pair, draft));
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            if matches!(check(mid), None | Some(DraftBlockType::ZeroCredits)) {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        if low > 0 && check(low).is_none() {
            low
        } else {
            0
        }
    }

    /// Check `draft` against the live stock, room and credits by the plan
    /// rule its action runs, as [`apply_inventory_action_commands`] would.
    pub(crate) fn check_draft(&self, pair: InventoryPair, draft: &InventoryDraft) -> DraftCheck {
        let items = self.items();
        let have = self.source_count(pair, draft);
        let quantity = draft.quantity;
        let block = match (quantity, pair.partner) {
            (0, _) => Some(DraftBlockType::Quantity),
            // A jettison leaves the player's own stack.
            (quantity, None) => (quantity > have).then_some(DraftBlockType::Stock),
            (quantity, Some(other)) => {
                let (_, own_stock, _, own_cr) = self.ship(pair.own);
                let (_, their_stock, _, their_cr) = self.ship(other);
                let action = draft.action;
                match (action.transfer(), action.trade(), action.storage()) {
                    (Some(transfer), ..) => plan_item_transfer(
                        items,
                        transfer,
                        self.may_take(pair),
                        &draft.item,
                        Some(quantity),
                        own_stock,
                        their_stock,
                    )
                    .err()
                    .map(DraftBlockType::of_transfer),
                    (None, Some(trade), _) => plan_item_trade(
                        items,
                        trade,
                        self.prices(pair, &draft.item),
                        self.lawful(pair),
                        &draft.item,
                        Some(quantity),
                        own_stock,
                        own_cr,
                        their_stock,
                        their_cr,
                    )
                    .err()
                    .map(DraftBlockType::of_trade),
                    (None, None, Some((direction, InventoryStoreType::Ship(ship)))) => {
                        let transfer = match direction {
                            ItemStorageType::Store => ItemTransferType::Give,
                            ItemStorageType::Withdraw => ItemTransferType::Take,
                        };
                        if self.own_holds(pair).contains(&ship) {
                            plan_item_transfer(
                                items,
                                transfer,
                                true,
                                &draft.item,
                                Some(quantity),
                                own_stock,
                                self.ship(ship).1,
                            )
                            .err()
                            .map(DraftBlockType::of_transfer)
                        } else {
                            Some(DraftBlockType::Other)
                        }
                    }
                    (None, None, Some((direction, InventoryStoreType::Station))) => {
                        plan_item_storage(
                            items,
                            direction,
                            true,
                            self.storage(pair),
                            &draft.item,
                            Some(quantity),
                            own_stock,
                        )
                        .err()
                        .map(DraftBlockType::of_storage)
                    }
                    // Jettison is an undocked move.
                    (None, None, None) => Some(DraftBlockType::Other),
                }
            }
        };
        let prices = draft
            .action
            .trade()
            .filter(|_| self.deals_in(pair, &draft.item))
            .and_then(|trade| Some((trade, self.prices(pair, &draft.item)?)));
        let price_cr = prices.map(|(trade, prices)| trade_price_cr(trade, prices, quantity));
        let side_cr = |trade: ItemTradeType, price: ItemPrice| match trade {
            ItemTradeType::Buy => price.ask_cr,
            ItemTradeType::Sell => price.bid_cr,
        };
        let unit_price = prices.and_then(|(trade, prices)| match prices {
            TradePriceType::Market(price) => Some((side_cr(trade, price), false)),
            TradePriceType::Scarcity { .. } => self
                .quote(pair, &draft.item)
                .map(|quote| (side_cr(trade, quote.price), true)),
            TradePriceType::Owned => None,
        });
        DraftCheck {
            have,
            price_cr,
            unit_price,
            block,
        }
    }
}

/// What keeps an open draft from moving, by the part of the form that
/// shows it. The form names no refusal in words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DraftBlockType {
    /// No whole number, or zero: the field shows it and Confirm is greyed.
    Quantity,
    /// The source holds fewer than the quantity: the stock is in the danger
    /// tone.
    Stock,
    /// The target has `free_g` grams of room, less than the quantity's mass:
    /// the total weight is in the danger tone with the room beside it.
    Room { free_g: u32 },
    /// The partner does not trade or does not deal in the item, or the
    /// seller's balance would overflow: the price is in the danger tone.
    Price,
    /// The buyer holds `credits`, fewer than the price: the price is in the
    /// danger tone with the buyer's balance beside it.
    Credits { credits: u32 },
    /// A Sell whose units each bid 0 cr, so it earns no credit: the price is
    /// in the danger tone, as for [`Self::Price`].
    ZeroCredits,
    /// A partner no longer eligible, or a hold no longer docked, which the
    /// columns show.
    Other,
}

impl DraftBlockType {
    fn of_transfer(refusal: ItemTransferRefusalType) -> Self {
        match refusal {
            ItemTransferRefusalType::NotLootable => Self::Other,
            ItemTransferRefusalType::NoQuantity | ItemTransferRefusalType::ZeroQuantity => {
                Self::Quantity
            }
            ItemTransferRefusalType::Short { .. } => Self::Stock,
            ItemTransferRefusalType::NoRoom { free_g } => Self::Room { free_g },
        }
    }

    fn of_trade(refusal: ItemTradeRefusalType) -> Self {
        match refusal {
            ItemTradeRefusalType::NoQuantity | ItemTradeRefusalType::ZeroQuantity => Self::Quantity,
            ItemTradeRefusalType::Short { .. } => Self::Stock,
            ItemTradeRefusalType::NoRoom { free_g } => Self::Room { free_g },
            ItemTradeRefusalType::ZeroCredits => Self::ZeroCredits,
            ItemTradeRefusalType::NoCredits { credits } => Self::Credits { credits },
            ItemTradeRefusalType::NotTrader
            | ItemTradeRefusalType::NotDealt
            | ItemTradeRefusalType::CreditOverflow => Self::Price,
        }
    }

    fn of_storage(refusal: ItemStorageRefusalType) -> Self {
        match refusal {
            ItemStorageRefusalType::NotDocked
            | ItemStorageRefusalType::NoStorageSite
            | ItemStorageRefusalType::UnknownItem => Self::Other,
            ItemStorageRefusalType::NoQuantity | ItemStorageRefusalType::ZeroQuantity => {
                Self::Quantity
            }
            ItemStorageRefusalType::NotEnoughItems { .. } => Self::Stock,
            ItemStorageRefusalType::StorageFull { free_g }
            | ItemStorageRefusalType::HoldFull { free_g } => Self::Room { free_g },
        }
    }
}
