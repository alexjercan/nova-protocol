//! The Inventory pane's whole-hull strip: its block, its command and its
//! timer.
//!
//! While the player ship is docked with a partner it may loot (neutralized,
//! or a derelict carrying [`LootableShipMarker`]) that is not a living
//! station, a compact block over the lists stands in a grid of an action
//! column, a label column and a value column. Its rows: Strip beside the
//! whole strip and its time, the running section, the sections taken, under
//! them one tile per part that names what the strip recovered so far over
//! what it plans to give, Take all beside the Cargo meter, and Take credits
//! beside the wreck's balance ([`place_loot_row`]). An empty Credits row
//! keeps its space without a control. The Cargo meter stacks the player's
//! hold, the wreck's cargo and the parts still to come in hold
//! order up to the capacity, and outlines past a capacity mark the mass
//! that would not fit ([`cargo_meter`]). Its legend stands in the figure
//! column while the lists stand side by side, else in a row under the bar. Every meter's bar shares one grid track, so the
//! bars are one width; they shrink together where the figures need the
//! room. While one list shows
//! (`InventoryLayoutType::OneList` or `OneColumn`), the block stands over the Target list only: over the Ship
//! or Craft list it left about two table rows at 1280x720 and UI scale
//! 150 %. Every list shows it while all stand side by side. The plan of the
//! sections still live is an estimate at their current health, so it
//! changes as they take damage. A click raises a
//! [`HullStripCommand`]; [`apply_hull_strip_commands`] plans it with
//! [`plan_strip_press`], takes the partner's whole hold, a dead station's
//! whole storage and its balance as Take all does, and starts a
//! [`HullStripJob`] on the player ship. When that take would leave anything
//! behind, at the player's own dead station, or while a hull the player owns
//! is parked at the partner, the strip does not start and nothing moves: the
//! button is disabled by the same rule. A hold short of room shows as the
//! Cargo meter's Over by; that and a wreck balance the player's credits
//! cannot hold are named in the button's hover. The other two causes have no
//! sign in the pane, so the disabled button carries a tag word
//! (`OWN STATION`, `OWN SHIP PARKED`) through its [`VerbGate`]. The block
//! writes no result line: the meters, the part tiles and the hold show a
//! strip start, run and end.
//! [`advance_hull_strip`] runs the job on the game clock, with the pane open
//! or shut, so the player starts it and flies on; the TAB interface's pause
//! holds it like any other game work.
//!
//! The job takes one live section at a time, the one [`next_strip_section`]
//! names: the farthest from the berth, the berth port last. When a section's
//! timer ends, [`plan_strip_step`] plans its parts: they go into the
//! player's hold, one `Stripped` report is queued, and a
//! [`SectionStripRequest`] takes the section off. A hold too full for them
//! holds the job at that section until there is room. Before the berth's
//! parts, the job takes what fits of anything put into the wreck's hold or
//! balance during the strip, and holds there until the rest fits, so the
//! wreck never despawns with loot in it. The berth brings the parts of
//! every section the wreck lost before, its [`ShipSalvage`] pool, and holds
//! the same way until they fit with its own. The berth's parts end the
//! strip: the player lets go of the dock and the wreck despawns. The job
//! stops when the player undocks or docks with another hull; every section
//! already taken stays taken.
//!
//! Salvage Recovery pays with each section. The job reads the player's
//! recovery share when it starts and keeps it in a [`StripRecovery`]; each
//! section taken pays, by [`plan_strip_step`], the whole parts the sections
//! taken so far are owed less what they were paid, in the same hold check as
//! the section's own parts. A held section pays nothing until it fits. A
//! stopped strip keeps what it paid and drops the fractions; a new strip
//! counts only the sections still on the hull. The plan and the tiles count
//! the recovery the strip would pay from here.
//!
//! Touch this module when changing what the strip block shows or what Strip
//! does.

mod refurbishment;

use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*, ui_widgets::Activate};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{button, metrics, text, text_toned, TextRole, VerbGate},
    theme::UiColorType,
    widget::{
        ButtonCueType, ButtonSpec, ThemedBorder, ThemedFill, ThemedImageTint, ThemedRadius,
        ThemedText, Tooltip,
    },
};
pub(crate) use refurbishment::{read_refurbishment, update_refurbishment, RefurbishmentRead};
pub use refurbishment::{INVENTORY_REFURBISH_BUTTON, INVENTORY_REFURBISH_PROGRESS};

use super::{
    items::TAKE_CREDITS_LABEL, loot_text, take_loot, InventoryLayoutType, InventoryListType,
    InventoryRuntime, InventoryShips, LootPart, LootPartType, LootRow,
};
use crate::{
    hull::design_section_code,
    icons::InterfaceIcons,
    pane::{card_node, spawn_part_tile},
};

/// The name of the strip block, shown only while docked with a wreck.
pub const INVENTORY_STRIP_BLOCK: &str = "InventoryStripBlock";

/// The name of the Strip button.
pub const INVENTORY_STRIP_BUTTON: &str = "InventoryStripButton";

/// The name of the strip block's whole-strip time text.
pub const INVENTORY_STRIP_PROGRESS: &str = "InventoryStripProgress";

/// A request to strip the whole docked partner, raised by the strip block's
/// Strip button.
#[derive(Message, Clone, Copy, Debug, Default)]
pub struct HullStripCommand;

/// A cell of the rows that only a strip fills: the Strip button, its meters and
/// its yield. They go when the run has no [`InterfaceFeatureType::Strip`].
#[derive(Component)]
pub(crate) struct StripWorkCell;

/// The strip block over the partner column, shown only while
/// [`StripPartner::recyclable`] holds.
#[derive(Component)]
pub(crate) struct StripBlock;

/// A text of the strip block that [`update_strip_block`] refreshes.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StripBlockField {
    /// The time a strip takes, the time left, or `Held`.
    Time,
    /// The running section's code and its time left.
    Step,
    /// Sections taken over the hull's sections.
    Sections,
    /// The narrow Cargo figure: the hold after the strip over its capacity.
    Cargo,
    /// Total refurbishment work.
    Refurbishment,
}

/// A meter fill of the strip block.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StripBlockFill {
    Total,
    Step,
    Sections,
    Refurbishment,
}

/// A part of the Cargo meter: a segment of its bar, and the legend weight
/// of the same name.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StripCargoPart {
    /// The player's hold now.
    Onboard,
    /// The wreck's hold, and a dead station's storage, now.
    Target,
    /// The parts the strip plans to give from here.
    Salvage,
    /// The room left after them.
    Free,
    /// The mass past the capacity.
    Over,
    /// The capacity: the mark on the bar, shown while over.
    Capacity,
}

/// Which form of the Cargo legend a node belongs to: the wide form in the
/// figure column while the lists stand side by side
/// (`InventoryLayoutType::Lists`), else the narrow form of a total figure
/// and a row of chips under the bar.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StripCargoLegend {
    Wide,
    Narrow,
}

/// A legend weight text of the Cargo meter.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StripCargoWeight(StripCargoPart);

/// A Cargo legend node shown only while the meter is over capacity, in the
/// legend form it belongs to.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StripCargoOver(StripCargoLegend);

/// The node under the Total figure that carries a held section's need as
/// its hover.
#[derive(Component)]
pub(crate) struct StripHeldHint;

/// The Cargo meter's figures, in grams. Each part counts what fits of it in
/// hold order (Onboard, Target, Salvage) up to the capacity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StripCargoMeter {
    pub(crate) onboard_g: u64,
    pub(crate) target_g: u64,
    pub(crate) salvage_g: u64,
    pub(crate) capacity_g: u64,
    /// Onboard, Target and Salvage summed.
    pub(crate) total_g: u64,
    /// The capacity left after the total, zero when over.
    pub(crate) free_g: u64,
    /// The total past the capacity, zero when it fits.
    pub(crate) over_g: u64,
}

impl StripCargoMeter {
    /// The bar's scale: the capacity, or the total when it is larger.
    fn scale_g(&self) -> u64 {
        self.capacity_g.max(self.total_g)
    }

    /// The grams `part` draws on the bar.
    fn bar_g(&self, part: StripCargoPart) -> u64 {
        let fit_onboard = self.onboard_g.min(self.capacity_g);
        let fit_target = self.target_g.min(self.capacity_g - fit_onboard);
        let fit_salvage = self
            .salvage_g
            .min(self.capacity_g - fit_onboard - fit_target);
        match part {
            StripCargoPart::Onboard => fit_onboard,
            StripCargoPart::Target => fit_target,
            StripCargoPart::Salvage => fit_salvage,
            StripCargoPart::Free => self.free_g,
            StripCargoPart::Over => self.over_g,
            StripCargoPart::Capacity => 0,
        }
    }

    /// The share of the bar `part` takes; for the capacity mark, its place.
    fn share(&self, part: StripCargoPart) -> f32 {
        let scale = self.scale_g();
        if scale == 0 {
            return 0.0;
        }
        let grams = match part {
            StripCargoPart::Capacity => self.capacity_g,
            _ => self.bar_g(part),
        };
        grams as f32 / scale as f32
    }

    /// The legend weight of `part`.
    fn weight_g(&self, part: StripCargoPart) -> u64 {
        match part {
            StripCargoPart::Onboard => self.onboard_g,
            StripCargoPart::Target => self.target_g,
            StripCargoPart::Salvage => self.salvage_g,
            StripCargoPart::Free => self.free_g,
            StripCargoPart::Over => self.over_g,
            StripCargoPart::Capacity => self.capacity_g,
        }
    }
}

/// The Cargo meter of a hold holding `onboard_g` of `capacity_g`, with the
/// wreck's `target_g` and the strip's `salvage_g` still to come.
pub(crate) fn cargo_meter(
    onboard_g: u64,
    target_g: u64,
    salvage_g: u64,
    capacity_g: u64,
) -> StripCargoMeter {
    let total_g = onboard_g.saturating_add(target_g).saturating_add(salvage_g);
    StripCargoMeter {
        onboard_g,
        target_g,
        salvage_g,
        capacity_g,
        total_g,
        free_g: capacity_g.saturating_sub(total_g),
        over_g: total_g.saturating_sub(capacity_g),
    }
}

// The strip preview can combine several holders; even an unrepresentably
// large projection is still over the receiving hold's capacity.
fn projected_stock_g<'a>(
    items: &GameItems,
    stacks: impl Iterator<Item = (&'a ItemDesignId, u64)>,
) -> u64 {
    stacks.fold(0_u64, |total, (item, count)| {
        total.saturating_add(u64::from(items.design(item).mass_g).saturating_mul(count))
    })
}

/// A cell of the running section's row, shown while a strip job exists.
#[derive(Component)]
pub(crate) struct StripStepRow;

/// The strip block cell that holds a [`LootPart`] of this kind while the
/// block shows.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StripLootSlot(pub(crate) LootPartType);

/// Layout nodes that keep the Credits row in place at zero balance.
#[derive(Component)]
pub(crate) enum StripCreditsCell {
    Footprint,
    Label,
}

/// The widest a meter's bar gets, in logical px. The bar track shrinks from
/// it, down to [`STRIP_BAR_MIN_W`], before a figure leaves the block.
const STRIP_BAR_W: f32 = 440.0;

/// The narrowest a meter's bar gets, in logical px.
const STRIP_BAR_MIN_W: f32 = 24.0;

/// The part tiles, with what they last drew so they rebuild only on a change.
#[derive(Component, Default)]
pub(crate) struct StripYieldTiles(Vec<StripYieldTile>);

/// One part a strip gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct StripYieldTile {
    item: ItemDesignId,
    /// Parts recovered so far (the job's `yielded` sum; the player may have
    /// moved them since); `None` before the strip starts.
    yielded: Option<u32>,
    /// `yielded` plus the plan of the sections still live.
    planned: u32,
}

/// The Strip button: hidden while a strip runs or the partner is not a wreck,
/// disabled while the loot it takes first does not fit, with the cause as
/// its hover.
#[derive(Component)]
pub(crate) struct StripBlockButton;

/// One live section of the docked partner.
struct LiveSection<'a> {
    entity: Entity,
    id: &'a str,
    health_share: f32,
    neighbours: &'a [Entity],
}

/// The docked partner a strip reads.
pub(crate) struct StripPartner<'a> {
    pub(crate) entity: Entity,
    /// The partner's port that holds the dock.
    berth: Entity,
    living_station: bool,
    owned_station: bool,
    lootable: bool,
    /// The player's hulls parked at the partner.
    owned_hulls: u32,
    design: Option<&'a ShipDesignSections>,
    recipes: Option<&'a GameRecipes>,
    salvage_consts: Option<&'a GameSalvageConsts>,
    live: Vec<LiveSection<'a>>,
    /// The parts the partner's lost sections left, which the berth brings.
    salvage: &'a ShipSalvage,
}

impl StripPartner<'_> {
    /// Whether the strip block serves this partner: one the player may loot
    /// that is not a living station.
    pub(crate) fn recyclable(&self) -> bool {
        self.lootable && !self.living_station
    }

    /// The pane code of design section `id`, or the id when the partner has
    /// no design to number it from.
    fn code(&self, id: &str) -> String {
        self.design
            .and_then(|design| design_section_code(design, id))
            .unwrap_or_else(|| id.to_string())
    }

    fn target(&self, section: &LiveSection<'_>) -> StripTarget<'_> {
        let base = self
            .design
            .and_then(|design| design.get(section.id))
            .map(|section| &section.config.base);
        let recipe = base.and_then(|base| self.recipes?.section_recipe(&base.id));
        StripTarget {
            inputs: recipe.map_or(&[][..], |recipe| recipe.inputs.as_slice()),
            strip_yield: recipe.map_or(0.0, |_| {
                base.and_then(|base| base.strip_yield).unwrap_or_else(|| {
                    self.salvage_consts
                        .expect("assembly requires salvage constants")
                        .0
                        .default_strip_yield as f32
                })
            }),
            strip_keep: base.and_then(|base| base.strip_keep.as_ref()),
            health_share: section.health_share,
        }
    }

    /// The facts [`plan_hull_strip`] reads, with the Take all a strip runs
    /// first and the recovery it pays.
    fn hull(&self, loot: LootTake, recovery: StripRecovery) -> HullStripPartner<'_> {
        HullStripPartner {
            living_station: self.living_station,
            owned_station: self.owned_station,
            lootable: self.lootable,
            owned_hulls: self.owned_hulls,
            sections: self
                .live
                .iter()
                .map(|section| self.target(section))
                .collect(),
            loot,
            salvage: self.salvage,
            recovery,
        }
    }

    /// The live section a strip takes next, by [`next_strip_section`] with
    /// ties in pane code order.
    fn next(&self) -> Option<&LiveSection<'_>> {
        let mut order: Vec<(usize, (String, u32))> = self
            .live
            .iter()
            .enumerate()
            .map(|(index, section)| (index, code_order(&self.code(section.id))))
            .collect();
        order.sort_by(|a, b| a.1.cmp(&b.1));
        let next = next_strip_section(
            self.berth,
            order.iter().enumerate().map(|(rank, (index, _))| {
                let section = &self.live[*index];
                (section.entity, rank, section.neighbours)
            }),
        )?;
        self.live.iter().find(|section| section.entity == next)
    }

    fn live(&self, entity: Entity) -> Option<&LiveSection<'_>> {
        self.live.iter().find(|section| section.entity == entity)
    }
}

/// The player ship, the partner it is docked with and every fact a strip
/// reads.
#[derive(SystemParam)]
pub(crate) struct StripSite<'w, 's> {
    player: Query<
        'w,
        's,
        (Entity, Option<&'static DockedShip>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    partners: Query<
        'w,
        's,
        (
            Option<&'static ShipDesignSections>,
            Option<&'static Children>,
            Has<LootableShipMarker>,
            Has<NeutralizedMarker>,
            Has<StationMarker>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
            Option<&'static ParkedHulls>,
            &'static ShipSalvage,
        ),
        With<SpaceshipRootMarker>,
    >,
    sections: Query<
        'w,
        's,
        (
            &'static EntityId,
            &'static Health,
            Option<&'static ConnectedTo>,
        ),
        With<SectionMarker>,
    >,
    recipes: Option<Res<'w, GameRecipes>>,
    salvage_consts: Option<Res<'w, GameSalvageConsts>>,
    tree: Option<Res<'w, GameResearchTree>>,
    research: Option<Res<'w, PlayerResearch>>,
    features: Option<Res<'w, InterfaceFeatures>>,
}

impl StripSite<'_, '_> {
    /// Whether the run has Strip and Refurbish at all.
    pub(crate) fn offers_work(&self) -> bool {
        InterfaceFeatures::shown(self.features.as_deref(), InterfaceFeatureType::Strip)
    }

    /// The Salvage Recovery a strip that starts now pays: the share the
    /// player's held research and levels give, none while there is no
    /// research tree or player research.
    pub(crate) fn recovery(&self) -> StripRecovery {
        let share = match (&self.tree, &self.research) {
            (Some(tree), Some(research)) => {
                tree.salvage_recovery(&research.held(), &research.levels)
            }
            _ => 0.0,
        };
        StripRecovery::new(share)
    }

    /// The player ship, or `None` when there is not exactly one.
    pub(crate) fn player(&self) -> Option<Entity> {
        self.player.single().ok().map(|(player, _)| player)
    }

    /// The partner the player ship is docked with, or `None` while it is not
    /// docked.
    ///
    /// # Panics
    ///
    /// On a docked player whose connection is gone: `DockedShip` leaves with
    /// its connection.
    pub(crate) fn partner(&self) -> Option<StripPartner<'_>> {
        let (player, docked) = self.player.single().ok()?;
        let docked = docked?;
        let connection = self.connections.get(docked.connection).unwrap_or_else(|_| {
            panic!(
                "player ship {player:?} is docked through {:?}, which has no DockingConnection",
                docked.connection
            )
        });
        let (entity, berth) = if connection.first_ship == player {
            (connection.second_ship, connection.second_section)
        } else {
            (connection.first_ship, connection.first_section)
        };
        let (
            design,
            children,
            lootable,
            neutralized,
            station,
            derelict,
            owned_station,
            parked,
            salvage,
        ) = self.partners.get(entity).ok()?;
        let owned_hulls = parked.map_or(0, |parked| parked.iter().count());
        let live = children
            .into_iter()
            .flatten()
            .filter_map(|child| {
                let (id, health, connected) = self.sections.get(*child).ok()?;
                let health_share = if health.max > 0.0 {
                    health.current / health.max
                } else {
                    0.0
                };
                Some(LiveSection {
                    entity: *child,
                    id: id.0.as_str(),
                    health_share,
                    neighbours: connected.map_or(&[][..], |connected| connected.0.as_slice()),
                })
            })
            .collect();
        Some(StripPartner {
            entity,
            berth,
            living_station: station && !derelict,
            owned_station,
            lootable: lootable || neutralized,
            owned_hulls: u32::try_from(owned_hulls).expect("parked hulls fit in u32"),
            design,
            recipes: self.recipes.as_deref(),
            salvage_consts: self.salvage_consts.as_deref(),
            live,
            salvage,
        })
    }
}

/// The Strip rule the strip block's button and the press share:
/// [`plan_hull_strip`] of the docked `partner`, with the Take all of its hold,
/// a dead station's storage and its balance into the player's
/// ([`InventoryShips::loot`]) that a strip runs first. Returns the partner
/// as the rule read it beside the verdict: its loot is what a start takes,
/// or what a [`HullStripRefusalType::NoRoom`] leaves behind. The plan pays
/// from `recovery`: a new one for a strip that would start, or the running
/// strip's.
///
/// # Panics
///
/// On a partner with no player ship to take its loot: a partner is only
/// found from the player's dock.
pub(crate) fn plan_strip_press<'a>(
    items: &GameItems,
    ships: &InventoryShips,
    partner: Option<&'a StripPartner<'_>>,
    busy: bool,
    recovery: StripRecovery,
) -> (
    Option<HullStripPartner<'a>>,
    Result<HullStrip, HullStripRefusalType>,
) {
    let hull = partner.map(|partner| {
        let own = ships
            .ship_pair()
            .expect("a docked partner has a player ship")
            .own;
        partner.hull(ships.loot(items, own, partner.entity), recovery)
    });
    let verdict = plan_hull_strip(hull.as_ref(), busy);
    (hull, verdict)
}

/// How Strip answers a `refusal`: hidden where no strip can happen,
/// disabled for a hold or a balance short of room (the Cargo meter shows the
/// hold, the button's hover names both), and tagged for a cause with no sign
/// in the pane.
fn strip_gate(refusal: HullStripRefusalType) -> VerbGate {
    match refusal {
        HullStripRefusalType::OwnedStation => VerbGate::Tagged("OWN STATION"),
        HullStripRefusalType::OwnedHullsParked { .. } => VerbGate::Tagged("OWN SHIP PARKED"),
        HullStripRefusalType::NoRoom => VerbGate::Disabled,
        HullStripRefusalType::NotDocked
        | HullStripRefusalType::Busy
        | HullStripRefusalType::LivingStation
        | HullStripRefusalType::NotLootable => VerbGate::Hidden,
    }
}

/// The list order of a pane code: its prefix, then its number, so `HULL-2`
/// sorts before `HULL-10`. A code with no number sorts by its text alone.
fn code_order(code: &str) -> (String, u32) {
    match code.rsplit_once('-') {
        Some((prefix, index)) => match index.parse() {
            Ok(index) => (prefix.to_string(), index),
            Err(_) => (code.to_string(), 0),
        },
        None => (code.to_string(), 0),
    }
}

/// Parts by item name: `3 Panel, 1 Frame`, or `nothing`.
pub(crate) fn strip_parts_text(items: &GameItems, parts: &BTreeMap<ItemDesignId, u32>) -> String {
    if parts.is_empty() {
        return "nothing".to_string();
    }
    parts
        .iter()
        .map(|(item, count)| format!("{count} {}", items.design(item).name))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Game seconds as `2 min 05 s`, or `45 s` under a minute.
pub(crate) fn duration_text(secs: f32) -> String {
    let secs = secs.ceil() as u32;
    if secs < 60 {
        return format!("{secs} s");
    }
    format!("{} min {:02} s", secs / 60, secs % 60)
}

/// The tiles of `plan` (the live sections) and a running `job`'s yield,
/// in item id order.
fn yield_tiles(
    plan: &BTreeMap<ItemDesignId, u32>,
    job: Option<&HullStripJob>,
) -> Vec<StripYieldTile> {
    let yielded = job.map(|job| &job.yielded);
    let ids: BTreeSet<&ItemDesignId> = plan
        .keys()
        .chain(yielded.into_iter().flat_map(BTreeMap::keys))
        .collect();
    ids.into_iter()
        .map(|item| {
            let got = yielded.map(|yielded| yielded.get(item).copied().unwrap_or(0));
            StripYieldTile {
                item: item.clone(),
                yielded: got,
                planned: got.unwrap_or(0) + plan.get(item).copied().unwrap_or(0),
            }
        })
        .collect()
}

/// Build the strip block, hidden until [`update_strip_block`] finds a wreck:
/// a grid of the action, label, bar and figure tracks, in rows of Strip and
/// the Total meter, the Step meter shown while a strip runs, the Sections
/// meter, the part tiles under its bar, the Take all slot and the Cargo
/// meter, the narrow Cargo legend's row, and the Take credits slot and the
/// balance slot.
pub(crate) fn spawn_strip_block(panel: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    panel
        .spawn((
            StripBlock,
            Name::new(INVENTORY_STRIP_BLOCK),
            // The card frame in the Accent colour of a running job, with its
            // meter lines a list row gap apart.
            Node {
                display: Display::None,
                flex_shrink: 0.0,
                grid_template_columns: vec![
                    GridTrack::auto(),
                    GridTrack::auto(),
                    GridTrack::minmax(
                        MinTrackSizingFunction::Px(STRIP_BAR_MIN_W),
                        MaxTrackSizingFunction::Px(STRIP_BAR_W),
                    ),
                    GridTrack::fr(1.0),
                ],
                align_items: AlignItems::Center,
                column_gap: Val::Px(metrics::GAP),
                row_gap: Val::Px(metrics::GAP_S),
                ..card_node()
            },
            BorderColor::all(Color::NONE),
            ThemedBorder::alpha(UiColorType::Accent, 0.45),
            ThemedRadius::control(),
        ))
        .with_children(|block| {
            let mut work = Vec::new();
            let mut action = block.spawn(action_slot());
            work.push(action.id());
            action.with_children(|slot| {
                slot.spawn((
                    StripBlockButton,
                    Name::new(INVENTORY_STRIP_BUTTON),
                    button(ButtonSpec::control("Strip").primary()),
                    VerbGate::Hidden,
                    ButtonCueType::Owned,
                    Tooltip::default(),
                ))
                .observe(on_strip_button);
                slot.spawn((
                    StripStopButton,
                    button(ButtonSpec::control("Stop strip")),
                    VerbGate::Hidden,
                    ButtonCueType::Owned,
                ))
                .observe(stop_strip);
            });
            work.extend(spawn_meter_cells(
                block,
                "Total",
                StripBlockFill::Total,
                StripBlockField::Time,
            ));
            block.spawn((StripStepRow, Node::default()));
            for cell in
                spawn_meter_cells(block, "Step", StripBlockFill::Step, StripBlockField::Step)
            {
                block.commands().entity(cell).insert(StripStepRow);
            }
            work.push(block.spawn(Node::default()).id());
            work.extend(spawn_meter_cells(
                block,
                "Sections",
                StripBlockFill::Sections,
                StripBlockField::Sections,
            ));
            work.push(block.spawn(Node::default()).id());
            work.push(block.spawn(Node::default()).id());
            // The tiles start under the bars and wrap over the figures.
            work.push(
                block
                    .spawn((
                        StripYieldTiles::default(),
                        Node {
                            grid_column: GridPlacement::span(2),
                            min_width: Val::Px(0.0),
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(metrics::GAP_L),
                            row_gap: Val::Px(metrics::GAP_S),
                            ..default()
                        },
                    ))
                    .id(),
            );
            for cell in work {
                block.commands().entity(cell).insert(StripWorkCell);
            }
            block.spawn((StripLootSlot(LootPartType::TakeAll), action_slot()));
            spawn_cargo_cells(block, icons);
            block
                .spawn((
                    StripLootSlot(LootPartType::TakeCredits),
                    action_slot(),
                    Pickable::IGNORE,
                ))
                .with_child((
                    StripCreditsCell::Footprint,
                    ButtonSpec::row(TAKE_CREDITS_LABEL).footprint(),
                ));
            block.spawn((
                StripCreditsCell::Label,
                text("Credits", TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Visibility::Hidden,
            ));
            block.spawn((
                StripLootSlot(LootPartType::Balance),
                Node {
                    grid_column: GridPlacement::span(2),
                    align_self: AlignSelf::Stretch,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ));
            refurbishment::spawn_refurbishment(block);
        });
}

/// An action column cell: its verb at the block's left edge.
fn action_slot() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: Val::Px(metrics::GAP_S),
        ..default()
    }
}

/// A meter's label, bar and figure cells: `label`, a track holding `fill`,
/// and `field`.
fn spawn_meter_cells(
    block: &mut ChildSpawnerCommands,
    label: &str,
    fill: StripBlockFill,
    field: StripBlockField,
) -> [Entity; 3] {
    let label = block
        .spawn((
            text(label, TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
        ))
        .id();
    let bar = block
        .spawn((
            Node {
                height: Val::Px(8.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::TextSecondary, 0.25),
            ThemedRadius::control(),
        ))
        .with_children(|track| {
            track.spawn((
                fill,
                Node {
                    width: Val::Percent(0.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::new(UiColorType::Accent),
                ThemedRadius::control(),
            ));
        })
        .id();
    let value = (
        field,
        text("", TextRole::Value),
        TextLayout::new(Justify::Right, LineBreak::NoWrap),
    );
    let figure = if field == StripBlockField::Time {
        // The hover sits on a node over the text: a text node with a child
        // lays out at zero size.
        block
            .spawn((
                StripHeldHint,
                Tooltip::default(),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: true,
                },
                Node {
                    justify_self: JustifySelf::End,
                    ..default()
                },
            ))
            .with_child((value, Name::new(INVENTORY_STRIP_PROGRESS)))
            .id()
    } else {
        block
            .spawn((
                value,
                Node {
                    justify_self: JustifySelf::End,
                    ..default()
                },
            ))
            .id()
    };
    [label, bar, figure]
}

/// The Cargo row's label, bar and figure cells, then the narrow legend's
/// row under the bar. The bar holds one segment per [`StripCargoPart`] in
/// hold order and the capacity mark; it does not clip, so the mark stands
/// over and under it. The figure cell holds the narrow total figure and the
/// wide legend.
fn spawn_cargo_cells(block: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    block.spawn((
        text("Cargo", TextRole::Label),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    ));
    block
        .spawn((
            Name::new("StripCargoBar"),
            Node {
                height: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(Color::NONE),
            ThemedFill::alpha(UiColorType::TextSecondary, 0.25),
        ))
        .with_children(|track| {
            for part in [
                StripCargoPart::Onboard,
                StripCargoPart::Target,
                StripCargoPart::Salvage,
                StripCargoPart::Free,
                StripCargoPart::Over,
            ] {
                let mut segment = track.spawn((
                    part,
                    Name::new(format!("StripCargo{part:?}")),
                    // Shrinkable, so a part's 2 px floor takes its room from
                    // the others and the bar stays at its track's width.
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                ));
                cargo_swatch_paint(&mut segment, part, icons);
            }
            track.spawn((
                StripCargoPart::Capacity,
                Name::new("StripCargoCapacity"),
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    width: Val::Px(2.0),
                    top: Val::Px(-3.0),
                    bottom: Val::Px(-3.0),
                    margin: UiRect::left(Val::Px(-1.0)),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                ThemedFill::new(UiColorType::DangerText),
            ));
        });
    block
        .spawn(Node {
            justify_self: JustifySelf::End,
            ..default()
        })
        .with_children(|figure| {
            figure.spawn((
                StripBlockField::Cargo,
                StripCargoLegend::Narrow,
                text("", TextRole::Value),
                TextLayout::new(Justify::Right, LineBreak::NoWrap),
            ));
            figure
                .spawn((
                    StripCargoLegend::Wide,
                    Name::new("StripCargoLegend"),
                    Node {
                        display: Display::Grid,
                        grid_template_columns: vec![GridTrack::auto(); 6],
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(metrics::GAP_S),
                        row_gap: Val::Px(2.0),
                        ..default()
                    },
                ))
                .with_children(|legend| {
                    for (part, label) in [
                        (StripCargoPart::Onboard, "Onboard"),
                        (StripCargoPart::Target, "Target cargo"),
                        (StripCargoPart::Salvage, "Salvage est."),
                        (StripCargoPart::Free, "Free after"),
                        (StripCargoPart::Over, "Over by"),
                        (StripCargoPart::Capacity, "Capacity"),
                    ] {
                        let over = part == StripCargoPart::Over;
                        let mut swatch = legend.spawn(cargo_swatch_node());
                        cargo_swatch_paint(&mut swatch, part, icons);
                        if over {
                            swatch.insert(StripCargoOver(StripCargoLegend::Wide));
                        }
                        let mut name = legend.spawn(cargo_legend_label(label, over));
                        if over {
                            name.insert(StripCargoOver(StripCargoLegend::Wide));
                        }
                        let mut weight = legend.spawn(cargo_legend_weight(part, over));
                        weight.insert(Node {
                            justify_self: JustifySelf::End,
                            margin: UiRect::right(Val::Px(metrics::GAP_L)),
                            ..default()
                        });
                        if over {
                            weight.insert(StripCargoOver(StripCargoLegend::Wide));
                        }
                    }
                });
        });
    block.spawn((StripCargoLegend::Narrow, Node::default()));
    block
        .spawn((
            StripCargoLegend::Narrow,
            Name::new("StripCargoChips"),
            Node {
                grid_column: GridPlacement::span(3),
                min_width: Val::Px(0.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(metrics::GAP_L),
                row_gap: Val::Px(2.0),
                ..default()
            },
        ))
        .with_children(|chips| {
            for (part, label) in [
                (StripCargoPart::Onboard, "Onboard"),
                (StripCargoPart::Target, "Target cargo"),
                (StripCargoPart::Salvage, "Salvage est."),
                (StripCargoPart::Free, "Free after"),
                (StripCargoPart::Over, "Over by"),
            ] {
                let over = part == StripCargoPart::Over;
                let mut chip = chips.spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(metrics::GAP_S),
                    ..default()
                });
                if over {
                    chip.insert(StripCargoOver(StripCargoLegend::Narrow));
                }
                chip.with_children(|chip| {
                    let mut swatch = chip.spawn(cargo_swatch_node());
                    cargo_swatch_paint(&mut swatch, part, icons);
                    chip.spawn(cargo_legend_label(label, over));
                    chip.spawn(cargo_legend_weight(part, over));
                });
            }
        });
}

/// A Cargo legend swatch's box.
fn cargo_swatch_node() -> Node {
    Node {
        width: Val::Px(10.0),
        height: Val::Px(10.0),
        flex_shrink: 0.0,
        ..default()
    }
}

/// Paint `node` as `part` draws on the Cargo bar: the hold now in Accent,
/// the wreck's cargo in Info, the salvage estimate hatched in Nominal
/// greens, the free room as the bare track, and the overflow as a Danger
/// outline with no fill. The capacity has no swatch.
fn cargo_swatch_paint(node: &mut EntityCommands, part: StripCargoPart, icons: &InterfaceIcons) {
    let fill = |color| (BackgroundColor(Color::NONE), ThemedFill::new(color));
    match part {
        StripCargoPart::Onboard => {
            node.insert(fill(UiColorType::Accent));
        }
        StripCargoPart::Target => {
            node.insert(fill(UiColorType::Info));
        }
        StripCargoPart::Salvage => {
            node.insert(fill(UiColorType::NominalDark))
                .entry::<Node>()
                .and_modify(|mut node| node.overflow = Overflow::clip());
            node.with_child((
                ImageNode::new(icons.hatch()).with_mode(NodeImageMode::Tiled {
                    tile_x: true,
                    tile_y: true,
                    stretch_value: 1.0,
                }),
                ThemedImageTint::new(UiColorType::NominalLight),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
            ));
        }
        StripCargoPart::Free => {
            node.insert((
                BackgroundColor(Color::NONE),
                ThemedFill::alpha(UiColorType::TextSecondary, 0.25),
            ));
        }
        StripCargoPart::Over => {
            node.insert((
                BorderColor::all(Color::NONE),
                ThemedBorder::new(UiColorType::Danger),
            ))
            .entry::<Node>()
            .and_modify(|mut node| node.border = UiRect::all(Val::Px(2.0)));
        }
        StripCargoPart::Capacity => {}
    }
}

/// A Cargo legend label, in Danger for the Over by entry.
fn cargo_legend_label(label: &'static str, over: bool) -> impl Bundle {
    let color = if over {
        UiColorType::Danger
    } else {
        UiColorType::TextSecondary
    };
    (
        text_toned(label, TextRole::Label, color),
        TextLayout::new(Justify::Left, LineBreak::NoWrap),
    )
}

/// A Cargo legend weight that [`update_strip_block`] writes, in Danger for
/// the Over by entry.
fn cargo_legend_weight(part: StripCargoPart, over: bool) -> impl Bundle {
    let color = if over {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    (
        StripCargoWeight(part),
        text_toned("", TextRole::Label, color),
        TextLayout::new(Justify::Right, LineBreak::NoWrap),
    )
}

/// Keep the strip block on the docked partner and the running job: shown only
/// at a wreck, and while one list shows only over the Target list; the Strip
/// button while no strip runs, disabled while [`plan_strip_press`] refuses
/// for room, at the player's own station or for
/// a parked hull the player owns, the four meters, and the part tiles. The
/// Cargo meter reads [`cargo_meter`] of the player's hold, the wreck's cargo
/// and the plan from here, in the wide legend while the lists stand side by
/// side, else in the narrow one. A refusal for room names its cause, the
/// wreck cargo over capacity or a balance the player's credits cannot hold,
/// as the button's hover; the other two refusals tag the button through its
/// [`VerbGate`]. A held strip reads `Cargo full` on the Total row in Danger,
/// with its section's need and the room free now as that figure's hover.
#[expect(
    clippy::type_complexity,
    reason = "the block, its texts, its button, its fills and its tiles"
)]
#[expect(
    clippy::too_many_arguments,
    reason = "the strip rule's reads beside the block's nodes and the button state"
)]
pub(crate) fn update_strip_block(
    items: Option<Res<GameItems>>,
    icons: Res<InterfaceIcons>,
    runtime: Res<InventoryRuntime>,
    site: StripSite,
    ships: InventoryShips,
    mut commands: Commands,
    mut q_button: Query<(&mut VerbGate, &mut Tooltip), With<StripBlockButton>>,
    q_job: Query<(Option<&HullStripJob>, Has<RefurbishmentJob>), With<PlayerSpaceshipMarker>>,
    mut q_stop: Query<&mut VerbGate, (With<StripStopButton>, Without<StripBlockButton>)>,
    mut q_field: Query<(&StripBlockField, &mut Text, &mut ThemedText)>,
    mut q_fill: Query<(&StripBlockFill, &mut Node, &mut ThemedFill)>,
    mut q_shown: Query<
        (&mut Node, Has<StripBlock>),
        (
            Or<(With<StripBlock>, With<StripStepRow>)>,
            Without<StripBlockFill>,
            Without<StripBlockButton>,
            Without<StripCargoPart>,
            Without<StripCargoLegend>,
            Without<StripCargoOver>,
        ),
    >,
    mut cargo_nodes: StripCargoNodes,
    mut q_tiles: Query<(Entity, &mut StripYieldTiles)>,
) {
    let Some(items) = items else {
        return;
    };
    let player = site.player();
    let (job, refurbishing) = player
        .and_then(|player| q_job.get(player).ok())
        .unwrap_or_default();
    let partner = site.partner().filter(StripPartner::recyclable);
    let recovery = job.map_or_else(|| site.recovery(), |job| job.recovery.clone());
    let (hull, verdict) =
        plan_strip_press(&items, &ships, partner.as_ref(), job.is_some(), recovery);
    let no_room = matches!(verdict, Err(HullStripRefusalType::NoRoom));
    let offered = site.offers_work();
    let gate = if !offered {
        VerbGate::Hidden
    } else if refurbishing {
        VerbGate::Disabled
    } else {
        verdict
            .as_ref()
            .err()
            .map_or(VerbGate::Ready, |refusal| strip_gate(*refusal))
    };
    for mut stop in &mut q_stop {
        stop.set_if_neq(if job.is_some() && partner.is_some() {
            VerbGate::Ready
        } else {
            VerbGate::Hidden
        });
    }
    // Each meter as (fill share, fill colour, text, text colour).
    let empty = (0.0, UiColorType::Accent, String::new(), UiColorType::Text);
    let (mut total, mut step, mut sections, mut cargo) =
        (empty.clone(), empty.clone(), empty.clone(), empty);
    let mut meter = cargo_meter(0, 0, 0, 0);
    let mut refusal_hint = String::new();
    let mut held_hint = String::new();
    let mut tiles = Vec::new();
    if let (Some(partner), Some(hull), Some(player)) = (&partner, &hull, player) {
        let strip = hull.plan();
        let held = job.and_then(|job| job.paused);
        total = match job {
            None => (
                0.0,
                UiColorType::Accent,
                format!("{} to strip", duration_text(strip.duration_secs)),
                UiColorType::Text,
            ),
            Some(job) if held.is_some() => (
                job.progress(),
                UiColorType::Accent,
                "Cargo full".to_string(),
                UiColorType::Danger,
            ),
            Some(job) => (
                job.progress(),
                UiColorType::Accent,
                format!("{} left", duration_text(job.remaining_secs())),
                UiColorType::Text,
            ),
        };
        if let Some(running) = job.and_then(|job| job.step.as_ref()) {
            let (share, text) = if held.is_some() {
                (1.0, running.code.clone())
            } else if running.duration_secs > 0.0 {
                (
                    running.elapsed_secs / running.duration_secs,
                    format!(
                        "{}, {} left",
                        running.code,
                        duration_text(running.duration_secs - running.elapsed_secs)
                    ),
                )
            } else {
                (1.0, running.code.clone())
            };
            step = (share, UiColorType::Accent, text, UiColorType::Text);
        }
        let taken = job.map_or(0, |job| job.taken);
        let all = taken + partner.live.len() as u32;
        sections = (
            if all > 0 {
                taken as f32 / all as f32
            } else {
                0.0
            },
            UiColorType::Accent,
            format!("{taken} / {all}"),
            UiColorType::Text,
        );
        let (_, own, _, _) = ships.ship(player);
        // Take all's moved and retained stock together span the wreck's hold and storage.
        let target = hull
            .loot
            .taken
            .iter()
            .map(|(item, &count)| (item, u64::from(count)))
            .chain(hull.loot.stayed.iter().map(|(item, &count)| (item, count)));
        let salvage = strip
            .parts
            .iter()
            .map(|(item, &count)| (item, u64::from(count)));
        meter = cargo_meter(
            own.used_g(&items),
            projected_stock_g(&items, target),
            if offered {
                projected_stock_g(&items, salvage)
            } else {
                0
            },
            u64::from(own.capacity_g()),
        );
        let over = meter.over_g > 0;
        cargo = (
            0.0,
            UiColorType::Accent,
            format!(
                "{} / {}",
                kg_text(meter.total_g).trim_end_matches(" kg"),
                kg_text(meter.capacity_g)
            ),
            if over {
                UiColorType::Danger
            } else {
                UiColorType::Text
            },
        );
        if offered && no_room {
            let mut causes = Vec::new();
            if !hull.loot.stayed.is_empty() {
                let cargo_over_g = meter
                    .onboard_g
                    .saturating_add(meter.target_g)
                    .saturating_sub(meter.capacity_g);
                causes.push(format!("Target cargo over by {}", kg_text(cargo_over_g)));
            }
            if hull.loot.stayed_cr > 0 {
                causes.push("Wreck balance overflows your credits".to_string());
            }
            refusal_hint = causes.join("\n");
        }
        if let Some(HullStripPauseType::HoldFull { need_g, free_g }) = held {
            let needs = format!(
                "needs {}, {} free",
                kg_text(need_g),
                kg_text(u64::from(free_g))
            );
            held_hint = match job.and_then(|job| job.step.as_ref()) {
                Some(running) => format!("{} {needs}", running.code),
                None => needs,
            };
        }
        if offered {
            tiles = yield_tiles(&strip.parts, job);
        }
    }
    for (mut button, mut hint) in &mut q_button {
        if *button != gate {
            *button = gate.clone();
        }
        if hint.0 != refusal_hint {
            hint.0.clone_from(&refusal_hint);
        }
    }
    for (field, mut text, mut themed) in &mut q_field {
        let (_, _, line, color) = match field {
            StripBlockField::Time => &total,
            StripBlockField::Step => &step,
            StripBlockField::Sections => &sections,
            StripBlockField::Cargo => &cargo,
            StripBlockField::Refurbishment => continue,
        };
        if text.0 != *line {
            text.0.clone_from(line);
        }
        if themed.color != *color {
            themed.color = *color;
        }
    }
    for (fill, mut node, mut themed) in &mut q_fill {
        let (share, color, ..) = match fill {
            StripBlockFill::Total => &total,
            StripBlockFill::Step => &step,
            StripBlockFill::Sections => &sections,
            StripBlockFill::Refurbishment => continue,
        };
        let width = Val::Percent(share.clamp(0.0, 1.0) * 100.0);
        if node.width != width {
            node.width = width;
        }
        if themed.color != *color {
            themed.color = *color;
        }
    }
    let wide = runtime.layout == InventoryLayoutType::Lists;
    cargo_nodes.update(&meter, wide, &held_hint);
    let over_list =
        runtime.layout == InventoryLayoutType::Lists || runtime.list == InventoryListType::Target;
    for (mut node, block) in &mut q_shown {
        let display = match block {
            true if partner.is_some() && over_list => Display::Grid,
            false if partner.is_some() && job.is_some() => Display::Flex,
            _ => Display::None,
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (entity, mut drawn) in &mut q_tiles {
        if drawn.0 == tiles {
            continue;
        }
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|row| {
                for tile in &tiles {
                    let count = match tile.yielded {
                        Some(yielded) => format!("{yielded}/{}", tile.planned),
                        None => tile.planned.to_string(),
                    };
                    spawn_part_tile(row, &icons, &items, &tile.item, &count, UiColorType::Text);
                }
            });
        drawn.0.clone_from(&tiles);
    }
}

/// Show the strip's rows only in a run that has the work.
pub(crate) fn show_strip_work(site: StripSite, mut cells: Query<&mut Node, With<StripWorkCell>>) {
    let display = if site.offers_work() {
        Display::Flex
    } else {
        Display::None
    };
    for node in &mut cells {
        node.map_unchanged(|node| &mut node.display)
            .set_if_neq(display);
    }
}

/// The Cargo meter's nodes and the held hover that [`update_strip_block`]
/// writes.
#[derive(SystemParam)]
pub(crate) struct StripCargoNodes<'w, 's> {
    segments: Query<
        'w,
        's,
        (&'static StripCargoPart, &'static mut Node),
        (
            Without<StripBlockFill>,
            Without<StripCargoLegend>,
            Without<StripCargoOver>,
        ),
    >,
    shown: Query<
        'w,
        's,
        (
            &'static mut Node,
            &'static mut Visibility,
            Option<&'static StripCargoLegend>,
            Option<&'static StripCargoOver>,
        ),
        (
            Or<(With<StripCargoLegend>, With<StripCargoOver>)>,
            Without<StripBlockFill>,
        ),
    >,
    weights:
        Query<'w, 's, (&'static StripCargoWeight, &'static mut Text), Without<StripBlockField>>,
    held: Query<'w, 's, &'static mut Tooltip, (With<StripHeldHint>, Without<StripBlockButton>)>,
}

impl StripCargoNodes<'_, '_> {
    /// Draw `meter`: each bar segment's share, the capacity mark while over,
    /// the legend weights, the `wide` or narrow legend, the Over by entries
    /// while over, and `held_hint` as the Total figure's hover.
    fn update(&mut self, meter: &StripCargoMeter, wide: bool, held_hint: &str) {
        let over = meter.over_g > 0;
        for (part, mut node) in &mut self.segments {
            let percent = Val::Percent(meter.share(*part) * 100.0);
            // The Over segment's border would draw at zero width, so it and
            // the mark leave the bar while the total fits.
            if matches!(part, StripCargoPart::Over | StripCargoPart::Capacity) {
                let display = if over { Display::Flex } else { Display::None };
                if node.display != display {
                    node.display = display;
                }
            }
            if *part == StripCargoPart::Capacity {
                if node.left != percent {
                    node.left = percent;
                }
                continue;
            }
            if node.width != percent {
                node.width = percent;
            }
            // A part with mass keeps a sliver, so a small cargo still shows.
            let min = if *part != StripCargoPart::Free && meter.bar_g(*part) > 0 {
                Val::Px(2.0)
            } else {
                Val::Px(0.0)
            };
            if node.min_width != min {
                node.min_width = min;
            }
        }
        for (weight, mut text) in &mut self.weights {
            let line = kg_text(meter.weight_g(weight.0));
            if text.0 != line {
                text.0 = line;
            }
        }
        for (mut node, mut visibility, legend, over_entry) in &mut self.shown {
            if let Some(legend) = legend {
                let display = if (*legend == StripCargoLegend::Wide) == wide {
                    if *legend == StripCargoLegend::Wide {
                        Display::Grid
                    } else {
                        Display::Flex
                    }
                } else {
                    Display::None
                };
                if node.display != display {
                    node.display = display;
                }
            }
            match over_entry {
                // A wide entry keeps its grid place, so Capacity stays put.
                Some(StripCargoOver(StripCargoLegend::Wide)) => {
                    let shown = if over {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                    if *visibility != shown {
                        *visibility = shown;
                    }
                }
                Some(StripCargoOver(StripCargoLegend::Narrow)) => {
                    let display = if over { Display::Flex } else { Display::None };
                    if node.display != display {
                        node.display = display;
                    }
                }
                None => {}
            }
        }
        for mut hint in &mut self.held {
            if hint.0 != held_hint {
                hint.0 = held_hint.to_string();
            }
        }
    }
}

/// Keep each [`LootPart`] where the strip block's display puts it: in its
/// [`StripLootSlot`] while the block shows, with a passive footprint in
/// place of Take credits at zero balance; else in the [`LootRow`] under the
/// block, in [`LootPartType`] order, so the actions stay in reach where
/// the block is hidden (a lootable living station, or the Ship or Craft list
/// while one list shows). The row shows while it holds the parts. Runs after
/// [`update_strip_block`], which sets that display.
pub(crate) fn place_loot_row(
    mut commands: Commands,
    q_block: Query<&Node, With<StripBlock>>,
    q_slots: Query<(Entity, &StripLootSlot)>,
    q_parts: Query<(Entity, &LootPart, &ChildOf)>,
    q_children: Query<&Children>,
    mut q_row: Query<(Entity, &mut Node), (With<LootRow>, Without<StripBlock>)>,
    mut q_credits: Query<
        (&StripCreditsCell, &mut Node, &mut Visibility),
        (Without<StripBlock>, Without<LootRow>),
    >,
) {
    let (Ok(block), Ok((row, mut row_node))) = (q_block.single(), q_row.single_mut()) else {
        return;
    };
    let in_block = block.display != Display::None;
    let mut parts = Vec::new();
    for (entity, part, parent) in &q_parts {
        parts.push((part.0, entity));
        let was_in_block = parent.parent() != row;
        if part.0 == LootPartType::Balance && in_block != was_in_block {
            // Its digits must not size the Strip grid tracks or the Credits row.
            commands
                .entity(entity)
                .entry::<Node>()
                .and_modify(move |mut node| {
                    (node.position_type, node.right) = if in_block {
                        (PositionType::Absolute, Val::Px(0.0))
                    } else {
                        (PositionType::Relative, Val::Auto)
                    };
                });
        }
        if in_block {
            let slot = q_slots
                .iter()
                .find(|(_, slot)| slot.0 == part.0)
                .map(|(slot, _)| slot)
                .expect("the strip block has a cell for each loot part");
            if parent.parent() != slot {
                commands.entity(slot).add_child(entity);
            }
        }
    }
    if !in_block {
        parts.sort_unstable();
        let order: Vec<Entity> = parts.iter().map(|(_, entity)| *entity).collect();
        let held = q_children
            .get(row)
            .map_or(&[][..], |children| &children[..]);
        if held != order.as_slice() {
            commands.entity(row).replace_children(&order);
        }
    }
    let row_display = if !in_block && !parts.is_empty() {
        Display::Flex
    } else {
        Display::None
    };
    if row_node.display != row_display {
        row_node.display = row_display;
    }
    let credits_shown = in_block
        && parts
            .iter()
            .any(|(part, _)| *part == LootPartType::TakeCredits);
    for (cell, mut node, mut visibility) in &mut q_credits {
        match cell {
            StripCreditsCell::Footprint => {
                let display = if credits_shown {
                    Display::None
                } else {
                    Display::Flex
                };
                if node.display != display {
                    node.display = display;
                }
            }
            StripCreditsCell::Label => {
                visibility.set_if_neq(if credits_shown {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
        }
    }
}

#[derive(Component)]
pub(crate) struct StripStopButton;

fn stop_strip(_: On<Activate>, site: StripSite, mut commands: Commands) {
    if let Some(player) = site.player() {
        commands.entity(player).try_remove::<HullStripJob>();
    }
}

/// Raise a [`HullStripCommand`] when the Strip button is clicked.
fn on_strip_button(_activate: On<Activate>, mut strips: MessageWriter<HullStripCommand>) {
    strips.write(HullStripCommand);
}

/// Apply [`HullStripCommand`]s by the [`plan_strip_press`] rule: take the
/// partner's whole hold, a dead station's whole storage and its balance into
/// the player's, as Take all does, then start a [`HullStripJob`] on the
/// player ship with the player's Salvage Recovery share as it stands now.
/// No section moves until
/// its timer ends. A refusal moves nothing, the loot included, and buzzes.
pub(crate) fn apply_hull_strip_commands(
    mut messages: MessageReader<HullStripCommand>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StripSite,
    mut ships: InventoryShips,
    q_player: Query<(Has<HullStripJob>, Has<RefurbishmentJob>), With<PlayerSpaceshipMarker>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
) {
    if messages.is_empty() {
        return;
    }
    // One strip per frame: the job lands with the commands, so a second
    // command this frame would plan as not busy.
    messages.clear();
    let (Some(player), Some(items)) = (site.player(), items) else {
        return;
    };
    if !site.offers_work() {
        info!("strip: refused: the run does not list Strip");
        play_menu_deny(&mut commands, bank.as_deref());
        return;
    }
    let (stripping, refurbishing) = q_player.get(player).expect("the player ship has a root");
    let busy = stripping || refurbishing;
    let partner = site.partner();
    let (hull, verdict) = plan_strip_press(&items, &ships, partner.as_ref(), busy, site.recovery());
    let strip = match verdict {
        Ok(strip) => strip,
        Err(refusal) => {
            info!("strip: refused: {refusal:?}");
            play_menu_deny(&mut commands, bank.as_deref());
            return;
        }
    };
    let hull = hull.expect("a planned strip has a docked partner");
    let (loot, recovery) = (hull.loot, hull.recovery);
    let partner = partner.expect("a planned strip has a docked partner");
    let pair = ships
        .ship_pair()
        .expect("a docked partner has a player ship");
    take_loot(
        &items,
        &mut ships,
        pair,
        partner.entity,
        &loot,
        &mut commands,
    );
    let looted = loot_text(&items, &loot.taken, loot.taken_cr);
    info!(
        "strip: {:?} starts, took {}, {} sections, {:.0} s, expected {}",
        partner.entity,
        if loot.is_empty() { "nothing" } else { &looted },
        partner.live.len(),
        strip.duration_secs,
        strip_parts_text(&items, &strip.parts)
    );
    play_menu_select(&mut commands, bank.as_deref());
    commands.entity(player).insert(HullStripJob::new(
        partner.entity,
        strip.duration_secs,
        loot,
        recovery,
    ));
}

/// Run the player ship's [`HullStripJob`] on the game clock.
///
/// The job stops when the player is no longer docked with its partner. It
/// picks the next section by [`next_strip_section`] when it has none, or
/// when its section is gone some other way. When the section's timer ends,
/// [`plan_strip_step`] plans its parts with the Salvage Recovery they pay:
/// on a pause the job holds there and its recovery stays; otherwise the
/// parts go into the hold, the job takes the recovery after the section,
/// one `Stripped` report is queued, and
/// the section comes off by a [`SectionStripRequest`], or, for the berth, by
/// letting go of the dock and despawning the wreck. Before the berth's parts
/// the job takes what fits of the wreck's hold and balance, as Take all does,
/// and holds while any of it stays.
///
/// # Panics
///
/// On a finished section whose partner has no scenario id: every scenario
/// ship and station wears one.
pub(crate) fn advance_hull_strip(
    time: Res<Time>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StripSite,
    mut ships: InventoryShips,
    q_ids: Query<&EntityId>,
    mut q_job: Query<&mut HullStripJob, With<PlayerSpaceshipMarker>>,
) {
    let Some(player) = site.player() else {
        return;
    };
    let Ok(mut job) = q_job.get_mut(player) else {
        return;
    };
    let Some(partner) = site
        .partner()
        .filter(|partner| partner.entity == job.partner)
    else {
        info!("strip: stopped by the undock after {} sections", job.taken);
        commands.entity(player).remove::<HullStripJob>();
        return;
    };
    let Some(items) = items else {
        return;
    };
    // A section taken some other way (shot off) leaves the job for the next.
    if job
        .step
        .as_ref()
        .is_some_and(|step| partner.live(step.section).is_none())
    {
        job.step = None;
        job.paused = None;
    }
    if job.step.is_none() {
        let Some(next) = partner.next() else {
            // The berth is always live while the dock holds, so a docked
            // partner always has a next section.
            return;
        };
        let duration_secs = strip_duration_secs(partner.target(next).inputs);
        job.step = Some(HullStripStep {
            section: next.entity,
            section_id: next.id.to_string(),
            code: partner.code(next.id),
            elapsed_secs: 0.0,
            duration_secs,
        });
    }
    let step = job.step.clone().expect("the job has a step");
    if !step.is_done() {
        let step = job.step.as_mut().expect("the job has a step");
        step.elapsed_secs = (step.elapsed_secs + time.delta_secs()).min(step.duration_secs);
        if !step.is_done() {
            return;
        }
    }
    let section = partner.live(step.section).expect("the step is live");
    let hull = q_ids
        .get(partner.entity)
        .unwrap_or_else(|_| panic!("strip: partner {:?} has no scenario id", partner.entity));
    // Cargo and credits put into the wreck during the strip come off before
    // its berth, so the wreck never leaves the world with loot in it.
    if step.section == partner.berth {
        let sweep = ships.loot(&items, player, partner.entity);
        if !sweep.is_empty() {
            let pair = ships
                .ship_pair()
                .expect("a docked partner has a player ship");
            take_loot(
                &items,
                &mut ships,
                pair,
                partner.entity,
                &sweep,
                &mut commands,
            );
            info!(
                "strip: swept {} from '{}'",
                loot_text(&items, &sweep.taken, sweep.taken_cr),
                hull.0
            );
            for (item, &count) in &sweep.taken {
                *job.looted.taken.entry(item.clone()).or_insert(0) += count;
            }
            for (item, &count) in &sweep.taken_stored {
                *job.looted.taken_stored.entry(item.clone()).or_insert(0) += count;
            }
            job.looted.taken_cr += sweep.taken_cr;
        }
        if !sweep.is_whole() {
            // Credits stay only when the player's balance would overflow;
            // the hold then reads full with only the items' mass to come.
            let need_g = projected_stock_g(
                &items,
                sweep.stayed.iter().map(|(item, &count)| (item, count)),
            );
            let free_g = ships.ship(player).1.free_g(&items);
            let pause = HullStripPauseType::HoldFull { need_g, free_g };
            if job.paused != Some(pause) {
                info!("strip: held at {}: {pause:?}", step.code);
                job.paused = Some(pause);
            }
            return;
        }
    }
    let (mut own, mut reports) = ships.hold_mut(player);
    // The berth brings the hull's salvage pool, the parts of the sections it
    // lost before: the hull leaves the world with the berth.
    let pool = (step.section == partner.berth).then_some(partner.salvage);
    let planned = plan_strip_step(&items, partner.target(section), pool, &job.recovery, &own);
    let StripStepYield {
        parts,
        recovered,
        recovery,
    } = match planned {
        Ok(step) => step,
        Err(pause) => {
            if job.paused != Some(pause) {
                info!("strip: held at {}: {pause:?}", step.code);
                job.paused = Some(pause);
            }
            return;
        }
    };
    // The parts go into the hold and the recovery advances in one frame, so a
    // save sees both or neither.
    for (item, &count) in &parts {
        own.add(&items, item, count);
        *job.yielded.entry(item.clone()).or_insert(0) += count;
    }
    job.recovery = recovery;
    let text = strip_parts_text(&items, &parts);
    info!(
        "strip: {} of '{}' gave {text}, recovered {}",
        step.code,
        hull.0,
        strip_parts_text(&items, &recovered)
    );
    reports.0.push(ShipInventoryReport::Stripped {
        hull: hull.0.clone(),
        section: step.code.clone(),
        parts,
    });
    job.paused = None;
    job.step = None;
    job.done_secs += step.duration_secs;
    job.taken += 1;
    if step.section != partner.berth {
        commands.trigger(SectionStripRequest {
            entity: step.section,
            cause: SectionStripCauseType::Salvage,
        });
        return;
    }
    // The berth comes off last: let go of the dock first, so the release is
    // the ordinary one, then the wreck leaves the world.
    info!(
        "strip: '{}' is stripped whole after {} sections",
        hull.0, job.taken
    );
    commands.trigger(HullStrippedWhole {
        ship: player,
        hull: partner.entity,
    });
    commands.trigger(DockingReleaseRequest { entity: player });
    commands.entity(partner.entity).despawn();
    commands.entity(player).remove::<HullStripJob>();
}
