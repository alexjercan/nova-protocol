//! The Inventory pane's whole-hull strip: its block, its command and its
//! timer.
//!
//! While the player ship is docked with a partner it may loot (neutralized,
//! or a derelict carrying [`LootableShipMarker`]) that is not a living
//! station, a compact block over the lists stands in a grid of an action
//! column, a label column and a value column. Its rows: Strip beside the
//! whole strip and its time, the running section, the sections taken, under
//! them one tile per part that names what the strip recovered so far over
//! what it plans to give, Take all beside the Cargo meter (the hold with the
//! mass still to come), and Take credits beside the wreck's balance
//! ([`place_loot_row`]). Every meter's bar shares one grid track, so the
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
//! button is disabled by the same rule. A hold short of room paints the Cargo
//! meter in the danger tone; the other two causes have no sign in the pane,
//! so the disabled button carries a tag word (`OWN STATION`,
//! `OWN SHIP PARKED`) through its [`VerbGate`]. The block writes no result line: the meters, the part
//! tiles and the hold show a strip start, run and end.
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

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*, ui_widgets::Activate};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{button, metrics, text, TextRole, VerbGate},
    theme::UiColorType,
    widget::{ButtonCueType, ButtonSpec, ThemedBorder, ThemedFill, ThemedRadius, ThemedText},
};

use super::{
    loot_text, take_loot, InventoryLayoutType, InventoryListType, InventoryRuntime, InventoryShips,
    LootPart, LootPartType, LootRow,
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
    /// The hold, used over capacity, with the mass still to come or a held
    /// section's need.
    Cargo,
}

/// A meter fill of the strip block.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StripBlockFill {
    Total,
    Step,
    Sections,
    Cargo,
}

/// A cell of the running section's row, shown while a strip job exists.
#[derive(Component)]
pub(crate) struct StripStepRow;

/// The strip block cell that holds a [`LootPart`] of this kind while the
/// block shows.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StripLootSlot(pub(crate) LootPartType);

/// A cell of the Credits row, shown while the block holds a shown Take
/// credits.
#[derive(Component)]
pub(crate) struct StripCreditsRow;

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
/// disabled with a tooltip while the loot it takes first has no room.
#[derive(Component)]
pub(crate) struct StripBlockButton;

/// The recipe of a live section its hull's design does not list: a
/// hand-built hull has no design. It gives no part and takes the shortest
/// strip.
static NO_RECIPE: BuildRecipe = BuildRecipe {
    credits: 0,
    parts: BTreeMap::new(),
    strip_yield: 0.0,
    strip_keep: None,
};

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
        let recipe = self
            .design
            .and_then(|design| design.get(section.id))
            .map_or(&NO_RECIPE, |design| &design.config.base.build);
        StripTarget {
            recipe,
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
    tree: Option<Res<'w, GameResearchTree>>,
    research: Option<Res<'w, PlayerResearch>>,
}

impl StripSite<'_, '_> {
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
/// disabled for a hold short of room (the Cargo meter shows it), and tagged
/// for a cause with no sign in the pane.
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
/// meter, and the Take credits slot and the balance slot.
pub(crate) fn spawn_strip_block(panel: &mut ChildSpawnerCommands) {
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
            block.spawn(action_slot()).with_children(|slot| {
                slot.spawn((
                    StripBlockButton,
                    Name::new(INVENTORY_STRIP_BUTTON),
                    button(ButtonSpec::control("Strip").primary()),
                    VerbGate::Hidden,
                    ButtonCueType::Owned,
                ))
                .observe(on_strip_button);
            });
            spawn_meter_cells(block, "Total", StripBlockFill::Total, StripBlockField::Time);
            block.spawn((StripStepRow, Node::default()));
            for cell in
                spawn_meter_cells(block, "Step", StripBlockFill::Step, StripBlockField::Step)
            {
                block.commands().entity(cell).insert(StripStepRow);
            }
            block.spawn(Node::default());
            spawn_meter_cells(
                block,
                "Sections",
                StripBlockFill::Sections,
                StripBlockField::Sections,
            );
            block.spawn(Node::default());
            block.spawn(Node::default());
            // The tiles start under the bars and wrap over the figures.
            block.spawn((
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
            ));
            block.spawn((StripLootSlot(LootPartType::TakeAll), action_slot()));
            spawn_meter_cells(
                block,
                "Cargo",
                StripBlockFill::Cargo,
                StripBlockField::Cargo,
            );
            block.spawn((
                StripLootSlot(LootPartType::TakeCredits),
                StripCreditsRow,
                action_slot(),
            ));
            block.spawn((
                StripCreditsRow,
                text("Credits", TextRole::Label),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            ));
            block.spawn((
                StripLootSlot(LootPartType::Balance),
                StripCreditsRow,
                Node {
                    grid_column: GridPlacement::span(2),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                },
            ));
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
    let mut value = block.spawn((
        field,
        text("", TextRole::Value),
        TextLayout::new(Justify::Right, LineBreak::NoWrap),
        Node {
            justify_self: JustifySelf::End,
            ..default()
        },
    ));
    if field == StripBlockField::Time {
        value.insert(Name::new(INVENTORY_STRIP_PROGRESS));
    }
    [label, bar, value.id()]
}

/// Keep the strip block on the docked partner and the running job: shown only
/// at a wreck, and while one list shows only over the Target list; the Strip
/// button while no strip runs, disabled while [`plan_strip_press`] refuses
/// for room, at the player's own station or for
/// a parked hull the player owns, the four meters, and the part tiles. A hold
/// short of room for the take paints the Cargo meter in Danger; the other two
/// refusals tag the button through its [`VerbGate`]. A held strip reads `Cargo full` on the
/// Total row and shows the mass its section needs as the Cargo row's `+`, both in
/// Danger.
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
    mut q_button: Query<&mut VerbGate, With<StripBlockButton>>,
    q_job: Query<&HullStripJob, With<PlayerSpaceshipMarker>>,
    mut q_field: Query<(&StripBlockField, &mut Text, &mut ThemedText)>,
    mut q_fill: Query<(&StripBlockFill, &mut Node, &mut ThemedFill)>,
    mut q_shown: Query<
        (&mut Node, Has<StripBlock>),
        (
            Or<(With<StripBlock>, With<StripStepRow>)>,
            Without<StripBlockFill>,
            Without<StripBlockButton>,
        ),
    >,
    mut q_tiles: Query<(Entity, &mut StripYieldTiles)>,
) {
    let Some(items) = items else {
        return;
    };
    let player = site.player();
    let job = player.and_then(|player| q_job.get(player).ok());
    let partner = site.partner().filter(StripPartner::recyclable);
    let recovery = job.map_or_else(|| site.recovery(), |job| job.recovery.clone());
    let (hull, verdict) =
        plan_strip_press(&items, &ships, partner.as_ref(), job.is_some(), recovery);
    let no_room = matches!(verdict, Err(HullStripRefusalType::NoRoom));
    let gate = verdict
        .as_ref()
        .err()
        .map_or(VerbGate::Ready, |refusal| strip_gate(*refusal));
    for mut button in &mut q_button {
        if *button != gate {
            *button = gate.clone();
        }
    }
    // Each meter as (fill share, fill colour, text, text colour).
    let empty = (0.0, UiColorType::Accent, String::new(), UiColorType::Text);
    let (mut total, mut step, mut sections, mut cargo) =
        (empty.clone(), empty.clone(), empty.clone(), empty);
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
        let used_g = own.used_g(&items);
        let capacity_g = own.capacity_g();
        let share = if capacity_g > 0 {
            (used_g as f32 / capacity_g as f32).min(1.0)
        } else {
            1.0
        };
        let used = format!(
            "{} / {}",
            kg_text(u64::from(used_g)),
            kg_text(u64::from(capacity_g))
        );
        cargo = match held {
            Some(HullStripPauseType::HoldFull { need_g, .. }) => (
                share,
                UiColorType::Danger,
                format!("{used}  +{}", kg_text(need_g)),
                UiColorType::Danger,
            ),
            None => {
                let mass_g: u64 = strip
                    .parts
                    .iter()
                    .map(|(item, &count)| items.design(item).stack_mass_g(count))
                    .sum();
                let tone = if no_room {
                    UiColorType::Danger
                } else {
                    UiColorType::Accent
                };
                (
                    share,
                    tone,
                    format!("{used}  +{}", kg_text(mass_g)),
                    if no_room {
                        UiColorType::Danger
                    } else {
                        UiColorType::Text
                    },
                )
            }
        };
        tiles = yield_tiles(&strip.parts, job);
    }
    for (field, mut text, mut themed) in &mut q_field {
        let (_, _, line, color) = match field {
            StripBlockField::Time => &total,
            StripBlockField::Step => &step,
            StripBlockField::Sections => &sections,
            StripBlockField::Cargo => &cargo,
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
            StripBlockFill::Cargo => &cargo,
        };
        let width = Val::Percent(share.clamp(0.0, 1.0) * 100.0);
        if node.width != width {
            node.width = width;
        }
        if themed.color != *color {
            themed.color = *color;
        }
    }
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
                    spawn_part_tile(row, &icons, &items, &tile.item, &count);
                }
            });
        drawn.0.clone_from(&tiles);
    }
}

/// Keep each [`LootPart`] where the strip block's display puts it: in its
/// [`StripLootSlot`] while the block shows, with the Credits row shown while
/// Take credits is; else in the [`LootRow`] under the block, in
/// [`LootPartType`] order, so Take all and Take credits stay in reach where
/// the block is hidden (a lootable living station, or the Ship or Craft list
/// while one list shows). The row shows while it holds the parts. Runs after
/// [`update_strip_block`], which sets that display.
pub(crate) fn place_loot_row(
    mut commands: Commands,
    q_block: Query<&Node, With<StripBlock>>,
    q_slots: Query<(Entity, &StripLootSlot)>,
    q_parts: Query<(Entity, &LootPart, &ChildOf, Option<&VerbGate>)>,
    q_children: Query<&Children>,
    mut q_row: Query<(Entity, &mut Node), (With<LootRow>, Without<StripBlock>)>,
    mut q_credits: Query<&mut Node, (With<StripCreditsRow>, Without<StripBlock>, Without<LootRow>)>,
) {
    let (Ok(block), Ok((row, mut row_node))) = (q_block.single(), q_row.single_mut()) else {
        return;
    };
    let in_block = block.display != Display::None;
    let mut parts: Vec<(LootPartType, Entity)> = q_parts
        .iter()
        .map(|(entity, part, _, _)| (part.0, entity))
        .collect();
    parts.sort_unstable();
    if in_block {
        for (entity, part, parent, _) in &q_parts {
            let slot = q_slots
                .iter()
                .find(|(_, slot)| slot.0 == part.0)
                .map(|(slot, _)| slot)
                .expect("the strip block has a cell for each loot part");
            if parent.parent() != slot {
                commands.entity(slot).add_child(entity);
            }
        }
    } else {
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
        && q_parts.iter().any(|(_, part, _, gate)| {
            part.0 == LootPartType::TakeCredits
                && gate.is_some_and(|gate| *gate != VerbGate::Hidden)
        });
    let credits_display = if credits_shown {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut q_credits {
        if node.display != credits_display {
            node.display = credits_display;
        }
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
    q_player: Query<Has<HullStripJob>, With<PlayerSpaceshipMarker>>,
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
    let busy = q_player.get(player).expect("the player ship has a root");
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
        let duration_secs = strip_duration_secs(partner.target(next).recipe);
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
            let need_g = sweep
                .stayed
                .iter()
                .map(|(item, &count)| items.design(item).stack_mass_g(count))
                .sum();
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
        });
        return;
    }
    // The berth comes off last: let go of the dock first, so the release is
    // the ordinary one, then the wreck leaves the world.
    info!(
        "strip: '{}' is stripped whole after {} sections",
        hull.0, job.taken
    );
    commands.trigger(DockingReleaseRequest { entity: player });
    commands.entity(partner.entity).despawn();
    commands.entity(player).remove::<HullStripJob>();
}
