//! The TAB interface: one themed full-screen surface over the world,
//! with a Map pane, a Hull pane, an Inventory pane, a Jobs pane, a Ships
//! pane, a Stations pane, a Production pane, a Research pane, a Factions
//! pane and a Comms pane. The Inventory pane holds the Craft list and panel
//! (`crate::craft`).
//!
//! The running scenario's [`InterfaceFeatures`] set which panes exist: a
//! generated world shows every pane, a void world the ones it lists. A
//! hidden pane has no tab, no key stop and no link.
//!
//! TAB opens it from flight (`Unpaused -> Interface`) and closes it again.
//! The Right arrow and gamepad Y step Map -> Hull -> Inventory -> Jobs ->
//! Ships -> Stations -> Production -> Research -> Factions -> Comms -> Map
//! over the shown panes, the Left arrow steps back, and the buttons in the card's title row pick a pane. The first open shows Map; after that TAB reopens the
//! last pane. While the HUD shows `CALL SOS` ([`CallSosObjective`]), TAB
//! opens Hull, where the Distress block offers the call. The `;` command modal opens over the pane without tearing it
//! down, so closing the modal returns to the same pane with its scene, camera
//! and selection.
//!
//! Escape is not read here: the one back-out owner is
//! [`close_surface_from_menu_keys`](crate::terminal), so a single press never
//! closes both the modal and the pane.
//!
//! Touch this module when changing how the interface opens, which pane shows,
//! or the layout around the panes.

use bevy::{
    picking::pointer::PointerPressState,
    prelude::*,
    ui::Pressed,
    ui_widgets::{Activate, Button},
    window::PrimaryWindow,
};
use nova_gameplay::{
    prelude::{
        cr_digits, play_menu_select, play_time_text, Chart, ChartSectorEdge, Clocks,
        DerelictShipMarker, FreezeOwner, GameItems, InterfaceFeatureType, InterfaceFeatures,
        InterfaceTimeType, ItemDesignId, PlayerSpaceshipMarker, ShipCredits, SpaceshipRootMarker,
        StationMarker, WorldClock,
    },
    GameStates, PauseStates,
};
use nova_hud::prelude::CallSosObjective;
use nova_input::prelude::{
    ActionContext, ActiveContexts, InputBindings, InputDeviceType, InputSources,
};
use nova_ship::prelude::{DockedShip, DockingConnection, HeldPart};
use nova_sound::prelude::{PlaySound, SoundBank, SoundCategoryType, UiSfx};
use nova_ui::{
    prelude::*,
    theme::{UiColorType, BORDER_W},
};

use crate::{
    comms::comms_body,
    factions::factions_body,
    hull::{hull_body, spawn_hull_rebind_click_guard, HullRuntime},
    icons::{icon_node, InterfaceIcons},
    inventory::inventory_body,
    jobs::jobs_body,
    map::{
        on_map_viewport_click, spawn_map_overlays, spawn_map_panel, MapRuntime, MapViewportMarker,
    },
    production::production_body,
    research::research_body,
    ships::ships_body,
    stations::stations_body,
    terminal::NovaOsCloseTransition,
};

/// Which pane the TAB interface shows.
///
/// A resource, not a state: the pane is remembered while the interface is
/// closed, and it must survive the `;` modal opening over it.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum InterfacePaneType {
    /// The local-space map: contacts, range and bearing, and GOTO.
    #[default]
    Map,
    /// The hull the player controls: sections, repair, rebind and mates.
    Hull,
    /// What the player ship carries, and what a docked ship carries.
    Inventory,
    /// The jobs the player holds, always, and the docked station's board.
    Jobs,
    /// Every ship the player owns or hires, from anywhere, and the docked
    /// station's ships for hire.
    Ships,
    /// The player's stations, from anywhere, and the docked station with its
    /// price.
    Stations,
    /// Every production slot of every station the player owns, from
    /// anywhere.
    Production,
    /// One owned station's research tree and research queue, picked in a
    /// station select.
    Research,
    /// Every civilization the player has met, and the Ceasefire with an
    /// Enemy.
    Factions,
    /// Every line said to the player in the running scenario.
    Comms,
}

impl InterfacePaneType {
    /// Every pane, in title-row order, with its button label.
    const ALL: [(Self, &'static str); 10] = [
        (Self::Map, "Map"),
        (Self::Hull, "Hull"),
        (Self::Inventory, "Inventory"),
        (Self::Jobs, "Jobs"),
        (Self::Ships, "Ships"),
        (Self::Stations, "Stations"),
        (Self::Production, "Production"),
        (Self::Research, "Research"),
        (Self::Factions, "Factions"),
        (Self::Comms, "Comms"),
    ];

    /// The pane's tab label: `Jobs`.
    pub(crate) fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(pane, _)| *pane == self)
            .map(|(_, label)| *label)
            .expect("every pane has a tab")
    }

    /// The per-pane action context id its verbs are bound under.
    pub(crate) fn context_id(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Hull => "hull",
            Self::Inventory => "inventory",
            Self::Jobs => "jobs",
            Self::Ships => "ships",
            Self::Stations => "stations",
            Self::Production => "production",
            Self::Research => "research",
            Self::Factions => "factions",
            Self::Comms => "comms",
        }
    }

    /// The interface feature that shows the pane.
    pub(crate) fn feature(self) -> InterfaceFeatureType {
        match self {
            Self::Map => InterfaceFeatureType::Map,
            Self::Hull => InterfaceFeatureType::Hull,
            Self::Inventory => InterfaceFeatureType::Inventory,
            Self::Jobs => InterfaceFeatureType::Jobs,
            Self::Ships => InterfaceFeatureType::Ships,
            Self::Stations => InterfaceFeatureType::Stations,
            Self::Production => InterfaceFeatureType::Production,
            Self::Research => InterfaceFeatureType::Research,
            Self::Factions => InterfaceFeatureType::Factions,
            Self::Comms => InterfaceFeatureType::Comms,
        }
    }

    /// The panes `features` shows, in title-row order, with their labels.
    pub(crate) fn shown(
        features: Option<&InterfaceFeatures>,
    ) -> impl Iterator<Item = (Self, &'static str)> + '_ {
        Self::ALL
            .into_iter()
            .filter(move |(pane, _)| InterfaceFeatures::shown(features, pane.feature()))
    }

    /// The shown pane `by` tabs along the title row, round from the last to the
    /// first and back. `interface_next_tab` steps by 1: Map -> Hull -> Inventory -> Jobs -> Ships ->
    /// Stations -> Production -> Research -> Factions -> Comms -> Map when
    /// all show. `interface_prev_tab` steps by -1.
    fn step(self, by: isize, features: Option<&InterfaceFeatures>) -> Self {
        let shown: Vec<Self> = Self::shown(features).map(|(pane, _)| pane).collect();
        let at = shown.iter().position(|pane| *pane == self);
        at.map_or(self, |at| {
            shown[(at as isize + by).rem_euclid(shown.len() as isize) as usize]
        })
    }
}

/// Whether the Map can show its Sectors view: the run shows Sectors, and the
/// streamed world has armed its chart. A generated world arms only once its
/// player ship stands.
pub(crate) fn sectors_shown(
    features: Option<&InterfaceFeatures>,
    edge: Option<&ChartSectorEdge>,
) -> bool {
    edge.is_some() && InterfaceFeatures::shown(features, InterfaceFeatureType::Sectors)
}

/// The full-screen interface root. [`rebuild_interface_body`] builds the card
/// under it once and replaces only the pane body on a switch.
#[derive(Component)]
pub(crate) struct InterfaceRootMarker;

/// `interface_toggle` opens the interface from flight and closes it again.
/// This is the only reader of the key.
///
/// Opening needs a ship and a feature to show: `Playing` also covers the
/// editor's build mode, and an interface over a scene with no ship would have
/// nothing to show. A run with no [`InterfaceFeatures`], or an empty set, has
/// no interface. Closing is
/// ungated by the ship, but an armed section rebind owns the next key, so it
/// refuses the toggle rather than lose the capture. Under the command modal the
/// desk key is the prompt's completion, so `Commands` is left alone.
///
/// It answers only under [`InputMode::Normal`]: TAB typed into a focused
/// field is a character, not a close.
///
/// An open while the HUD shows `CALL SOS` picks the Hull pane, when the run
/// shows it: the chip names this key for the Distress block.
pub(crate) fn toggle_interface(
    sources: InputSources,
    bindings: Res<InputBindings>,
    mode: Option<Res<InputMode>>,
    player: Query<(), With<PlayerSpaceshipMarker>>,
    current: Res<State<PauseStates>>,
    mut next: ResMut<NextState<PauseStates>>,
    ship: Option<Res<HullRuntime>>,
    features: Option<Res<InterfaceFeatures>>,
    sos: Option<Res<CallSosObjective>>,
    mut pane: ResMut<InterfacePaneType>,
) {
    let Some(action) = bindings.get("interface_toggle") else {
        return;
    };
    if !sources.just_pressed(action) {
        return;
    }
    if mode.as_deref().copied().unwrap_or_default() != InputMode::Normal {
        return;
    }
    let can_open = !player.is_empty()
        && features
            .as_ref()
            .is_some_and(|features| !features.is_empty());
    let rebind_armed = ship.is_some_and(|ship| ship.rebind_armed());
    // The `CALL SOS` chip names this key: it opens on the Distress block.
    if *current.get() == PauseStates::Unpaused
        && can_open
        && !rebind_armed
        && sos.is_some_and(|sos| sos.shown())
        && InterfaceFeatures::shown(features.as_deref(), InterfaceFeatureType::Hull)
    {
        pane.set_if_neq(InterfacePaneType::Hull);
    }
    toggle_interface_state(*current.get(), can_open, rebind_armed, &mut next);
}

/// The one open-or-close step the toggle key and the card's Close button
/// share: flight opens the interface when a player ship exists and the run
/// shows a feature (`can_open`), the interface
/// closes to flight, and an armed section rebind refuses both so the capture
/// is not lost.
fn toggle_interface_state(
    current: PauseStates,
    can_open: bool,
    rebind_armed: bool,
    next: &mut NextState<PauseStates>,
) {
    if rebind_armed {
        return;
    }
    match current {
        PauseStates::Unpaused if can_open => next.set(PauseStates::Interface),
        PauseStates::Interface => next.set(PauseStates::Unpaused),
        PauseStates::Unpaused
        | PauseStates::Paused
        | PauseStates::Commands
        | PauseStates::Debug => {}
    }
}

/// Play the pause overlay's toggle blip as the interface opens from flight or
/// closes back to it.
///
/// Registered on those two transitions, not fired by the toggles: TAB and the
/// Escape back-out can both close the interface in one frame, and one
/// transition plays one cue. The command modal's transitions keep its own
/// power sweeps. The bank is absent on headless rigs, where the cue is a no-op.
pub(crate) fn play_interface_toggle(mut commands: Commands, bank: Option<Res<SoundBank<UiSfx>>>) {
    let Some(bank) = bank else {
        return;
    };
    commands.trigger(PlaySound::ui(
        bank.get(UiSfx::UiToggle),
        SoundCategoryType::UiClick,
    ));
}

/// `interface_next_tab` steps to the next shown pane and `interface_prev_tab`
/// to the one before, while the interface owns the screen. An armed section rebind takes the key instead: leaving the Hull pane
/// would drop the capture. The plugin runs it in [`InputMode::Normal`] only, so
/// a focused text field, such as the Inventory quantity, types the key instead.
///
/// [`InputMode::Normal`]: nova_ui::prelude::InputMode::Normal
pub(crate) fn step_interface_pane(
    sources: InputSources,
    bindings: Res<InputBindings>,
    current: Res<State<PauseStates>>,
    mut pane: ResMut<InterfacePaneType>,
    ship: Option<Res<HullRuntime>>,
    features: Option<Res<InterfaceFeatures>>,
) {
    if *current.get() != PauseStates::Interface {
        return;
    }
    if ship.is_some_and(|ship| ship.rebind_armed()) {
        return;
    }
    let pressed = |name| {
        bindings
            .get(name)
            .is_some_and(|action| sources.just_pressed(action))
    };
    let by =
        isize::from(pressed("interface_next_tab")) - isize::from(pressed("interface_prev_tab"));
    if by == 0 {
        return;
    }
    pane.set_if_neq(pane.step(by, features.as_deref()));
}

/// Put the remembered pane back on Map when the run's features change and
/// hide it: TAB reopens the last pane, and the last scenario may have shown
/// one this one does not.
pub(crate) fn keep_shown_pane(
    features: Option<Res<InterfaceFeatures>>,
    mut pane: ResMut<InterfacePaneType>,
) {
    let Some(features) = features.filter(|features| features.is_changed()) else {
        return;
    };
    if !features.is_empty() && !features.shows(pane.feature()) {
        *pane = InterfacePaneType::Map;
    }
}

/// Whether no press holds a button down. A pane that rebuilds its nodes waits
/// for this: a click is a press and a release on one entity, and the world
/// runs behind the interface, so a rebuild between the two would lose the
/// click. It reads the pointer as well as the button, because a release over
/// a node that is gone leaves [`Pressed`] on.
pub(crate) fn no_button_held(
    q_buttons: Query<(), (With<Button>, With<Pressed>)>,
    q_pointers: Query<&PointerPressState>,
) -> bool {
    q_buttons.is_empty() || !q_pointers.iter().any(PointerPressState::is_primary_pressed)
}

/// A button that opens another pane.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct PaneLink(pub(crate) InterfacePaneType);

/// Take a new link out of its row when the run's features hide the pane it
/// opens.
pub(crate) fn hide_links_to_hidden_panes(
    features: Option<Res<InterfaceFeatures>>,
    mut q_link: Query<(&PaneLink, &mut Node), Added<PaneLink>>,
) {
    for (link, mut node) in &mut q_link {
        if !InterfaceFeatures::shown(features.as_deref(), link.0.feature()) {
            node.display = Display::None;
        }
    }
}

/// Whether the interface is on screen: open, or covered by the command modal
/// that will return to it.
pub(crate) fn interface_shown(pause: &State<PauseStates>, close: &NovaOsCloseTransition) -> bool {
    match pause.get() {
        PauseStates::Interface => true,
        PauseStates::Commands => close.return_to == PauseStates::Interface,
        PauseStates::Unpaused | PauseStates::Paused | PauseStates::Debug => false,
    }
}

/// Spawn the interface root when the interface comes on screen, and despawn it
/// when it goes. The root outlives the command modal over it, so the pane's
/// scene is not rebuilt on the way back.
///
/// A change of the run's features while the root stands (a `scenario load`
/// from the command modal over it) despawns it, so the next frame builds the
/// tabs of the new run.
pub(crate) fn spawn_interface_root(
    mut commands: Commands,
    pause: Res<State<PauseStates>>,
    close: Res<NovaOsCloseTransition>,
    q_root: Query<Entity, With<InterfaceRootMarker>>,
    features: Option<Res<InterfaceFeatures>>,
    mut had_features: Local<bool>,
) {
    let moved = features
        .as_ref()
        .map_or(*had_features, |features| features.is_changed());
    *had_features = features.is_some();
    let shown = interface_shown(&pause, &close) && !moved;
    let roots: Vec<Entity> = q_root.iter().collect();
    assert!(
        roots.len() <= 1,
        "the TAB interface has {} roots; spawn_interface_root owns the only one",
        roots.len()
    );
    match (shown, roots.first()) {
        (true, None) => {
            commands
                .spawn((
                    InterfaceRootMarker,
                    Name::new("InterfaceRoot"),
                    Node {
                        position_type: PositionType::Absolute,
                        width: percent(100),
                        height: percent(100),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        padding: UiRect::all(px(metrics::GAP_XL)),
                        row_gap: px(metrics::GAP_L),
                        ..default()
                    },
                    // Above the flight HUD, below the command modal. The theme's
                    // screen background fills the whole window, as the design
                    // page's screen does: a fill on the top row alone showed as a
                    // dark band over the lit world.
                    GlobalZIndex(MENU_PANEL_Z),
                    BackgroundColor(Color::NONE),
                    ThemedFill::new(UiColorType::Background),
                ))
                .with_children(spawn_hull_rebind_click_guard);
        }
        (false, Some(&root)) => commands.entity(root).despawn(),
        _ => {}
    }
}

/// The interface's top row, over the card: the pane tabs, a rule, the mode
/// tags, the player balance in `cr`, the play clock, the next-pane hint and
/// Close, [`HEAD_GROUP_GAP`] apart, as the design page's head. The tabs stand
/// at the left end, so they never move. The gain a balance counts up to
/// stands left of it, on the screen background over the rule's end and the
/// mode tags, which hide while it shows, so a gain that comes and goes moves
/// nothing. A narrow row takes its room from the rule, then from the mode
/// tags.
#[derive(Component)]
pub(crate) struct InterfacePaneHead;

/// The node the shown pane's body is built in. Only its children are replaced
/// on a pane switch.
#[derive(Component)]
pub(crate) struct InterfacePaneBody;

/// The play clock right of the balance, `h:mm:ss` of armed play. Empty
/// until the world arms, which is when the [`Chart`] first holds the start
/// cell; a scenario with no streamed world never shows it, and its slot
/// takes no room while it is empty.
#[derive(Component)]
pub(crate) struct InterfacePaneClock;

/// The Close button at the right end of the title row.
#[derive(Component)]
pub(crate) struct InterfaceCloseButton;

/// The title row's next-pane hint: a key chip and the word `Next`. Hidden
/// when the card is narrower than [`NEXT_HINT_MIN_PX`].
#[derive(Component)]
pub(crate) struct InterfaceNextHint;

/// The key chip of [`InterfaceNextHint`], whose text follows the live
/// `interface_next_tab` binding.
#[derive(Component)]
pub(crate) struct InterfaceNextKey;

/// The title row's clock slot: a [`head_gap`] and [`InterfacePaneClock`],
/// hidden together while the clock is empty.
#[derive(Component)]
pub(crate) struct InterfacePaneClockSlot;

/// The narrowest UI, in logical px, that shows the next-pane hint. Under it
/// the ten tabs, the docked tags of a long station name, the balance and
/// Close fill the row: the hint gives way, or a 1024 px window leaves the
/// gain no room over the tags and an 853 px one pushes Close out of the row.
const NEXT_HINT_MIN_PX: f32 = 1120.0;

/// The narrowest UI, in logical px, that gives the tabs their full padding.
/// Under it they tighten, or a 1280 px window wraps the docked station's
/// name out of the row.
const FULL_TABS_MIN_PX: f32 = 1360.0;

/// The narrowest UI, in logical px, that holds the top row in one line. Under
/// it the tabs take a line of their own above the rest, or a 1024 px window at
/// 125% pushes Close out of the row.
const ONE_LINE_HEAD_MIN_PX: f32 = 900.0;

/// The row of pane tabs at the left end of the top row.
#[derive(Component)]
pub(crate) struct InterfaceTabStrip;

/// The space between the top row's groups: the mode tags, the balance, the
/// clock, the next-pane hint and Close.
const HEAD_GROUP_GAP: f32 = 12.0;

/// The space between the rule and what stands beside it.
const HEAD_RULE_MARGIN: f32 = 8.0;

/// The top row's rule: it takes the room the row has left, between the tabs
/// and the mode tags, in the head rule tone.
fn head_rule() -> impl Bundle {
    (
        Node {
            flex_grow: 1.0,
            min_width: px(0),
            height: px(BORDER_W),
            margin: UiRect::horizontal(px(HEAD_RULE_MARGIN)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::TextMuted, 0.6),
        Pickable::IGNORE,
    )
}

/// A [`HEAD_GROUP_GAP`] spacer between two groups of the top row. With the
/// row's [`metrics::GAP_S`] on each side it parts the groups by the design
/// page's 20 px.
fn head_gap() -> Node {
    Node {
        width: px(HEAD_GROUP_GAP),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The top row's mode tags: `Docked` and the docked station's name, or
/// nothing in flight. Holds the station name it shows, so the tags respawn
/// only when it changes.
#[derive(Component, Default)]
pub(crate) struct InterfaceModeTags(Option<String>);

/// The `Name` of the title row's mode tag slot, for tests and captures.
pub const INTERFACE_MODE_TAGS: &str = "InterfaceModeTags";

/// Write `Docked` and the docked station's name into the top row's mode
/// tags, and clear them while the player ship is not docked at a living
/// station. Runs with the pane shut too, as [`show_pane_clock`] does.
pub(crate) fn show_pane_mode_tags(
    mut commands: Commands,
    q_player: Query<
        (Entity, &DockedShip),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_connection: Query<&DockingConnection>,
    q_station: Query<Option<&Name>, (With<StationMarker>, Without<DerelictShipMarker>)>,
    mut q_tags: Query<(Entity, &mut InterfaceModeTags)>,
) {
    let Ok((slot, mut shown)) = q_tags.single_mut() else {
        return;
    };
    let station = q_player.single().ok().and_then(|(player, docked)| {
        let connection = q_connection.get(docked.connection).ok()?;
        let station = if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        };
        let name = q_station.get(station).ok()?;
        Some(name.map_or("Station", Name::as_str).to_string())
    });
    if shown.0 == station {
        return;
    }
    commands.entity(slot).despawn_children();
    if let Some(name) = &station {
        commands.entity(slot).with_children(|slot| {
            slot.spawn(tag("Docked", UiColorType::TextSecondary));
            slot.spawn(tag(name, UiColorType::Text));
        });
    }
    shown.0 = station;
}

/// Close the interface from its Close button, by the path the toggle key
/// takes.
fn on_interface_close_click(
    _activate: On<Activate>,
    current: Res<State<PauseStates>>,
    mut next: ResMut<NextState<PauseStates>>,
    ship: Option<Res<HullRuntime>>,
) {
    // Close only closes: the button stands on an open interface.
    toggle_interface_state(
        *current.get(),
        false,
        ship.is_some_and(|ship| ship.rebind_armed()),
        &mut next,
    );
}

/// Write the live key names into the chips that name the interface's own
/// keys: the Close chip `interface_toggle` and the Next chip
/// `interface_next_tab`, for the device the player pressed last. Repaints
/// when the bindings or the device change and on a new chip.
///
/// # Panics
///
/// When either action is not registered in [`InputBindings`].
pub(crate) fn refresh_card_head_keys(
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    q_new: Query<(), Or<(Added<InterfaceCloseButton>, Added<InterfaceNextKey>)>>,
    q_close: Query<Entity, With<InterfaceCloseButton>>,
    q_next: Query<Entity, With<InterfaceNextKey>>,
    q_children: Query<&Children>,
    mut q_label: Query<&mut Text, With<KeyChipLabel>>,
) {
    if !bindings.is_changed() && !device.is_changed() && q_new.is_empty() {
        return;
    }
    let shown = |action: &str| {
        bindings
            .get(action)
            .unwrap_or_else(|| panic!("the card head names `{action}`, which is not registered"))
            .hint_display(*device)
    };
    for (chips, key) in [
        (
            q_close.iter().collect::<Vec<_>>(),
            shown("interface_toggle"),
        ),
        (
            q_next.iter().collect::<Vec<_>>(),
            shown("interface_next_tab"),
        ),
    ] {
        for chip in chips {
            for node in q_children.iter_descendants(chip) {
                if let Ok(mut text) = q_label.get_mut(node) {
                    if text.0 != key {
                        text.0.clone_from(&key);
                    }
                }
            }
        }
    }
}

/// Hide the next-pane hint when the UI is narrower than
/// [`NEXT_HINT_MIN_PX`] logical px, and tighten the tabs when it is narrower
/// than [`FULL_TABS_MIN_PX`]. Under [`ONE_LINE_HEAD_MIN_PX`] the tabs stand on
/// a line of their own. So the tabs, the tags and the Close button keep their
/// room.
pub(crate) fn fit_card_head(
    q_window: Query<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut q_hint: Query<&mut Node, With<InterfaceNextHint>>,
    mut q_tab: Query<
        &mut Node,
        (
            With<ButtonValue<InterfacePaneType>>,
            Without<InterfaceNextHint>,
        ),
    >,
    mut q_strip: Query<
        &mut Node,
        (
            With<InterfaceTabStrip>,
            Without<InterfaceNextHint>,
            Without<ButtonValue<InterfacePaneType>>,
        ),
    >,
    mut q_head: Query<
        &mut Node,
        (
            With<InterfacePaneHead>,
            Without<InterfaceTabStrip>,
            Without<InterfaceNextHint>,
            Without<ButtonValue<InterfacePaneType>>,
        ),
    >,
) {
    let Ok(window) = q_window.single() else {
        return;
    };
    let width = ui_width(window, &scale);
    let display = if width < NEXT_HINT_MIN_PX {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut q_hint {
        if node.display != display {
            node.display = display;
        }
    }
    let padding = tab_padding(width < FULL_TABS_MIN_PX);
    for mut node in &mut q_tab {
        if node.padding != padding {
            node.padding = padding;
        }
    }
    // The tabs leave the flow and the head's top padding keeps their line
    // free, so the mode tags still shrink and never wrap to a third line.
    let (position, above) = if width < ONE_LINE_HEAD_MIN_PX {
        (PositionType::Absolute, metrics::CONTROL_H + metrics::GAP_S)
    } else {
        (PositionType::Relative, 0.0)
    };
    for mut node in &mut q_strip {
        if node.position_type != position {
            node.position_type = position;
            node.top = px(0);
            node.left = px(0);
        }
    }
    let (height, padding) = (px(metrics::CONTROL_H + above), UiRect::top(px(above)));
    for mut node in &mut q_head {
        if node.height != height {
            node.height = height;
            node.padding = padding;
        }
    }
}

/// The width the UI lays out in, in logical px: the window's logical width
/// over the [`UiScale`]. `Window::width` is before the scale, so at 150% on a
/// 1280 px window the UI has 853 px. Every layout breakpoint reads this.
pub(crate) fn ui_width(window: &Window, scale: &UiScale) -> f32 {
    window.width() / scale.0
}

/// The `Name` of the title row's play clock, for tests and captures.
pub const INTERFACE_PANE_CLOCK: &str = "InterfacePaneClock";

/// Write the play clock into the title row while the world is armed, and
/// empty it otherwise; an empty clock's slot takes no room. The clock's
/// digits are monospaced, so its ticks move nothing. Runs with the pane shut
/// too, at the cost of one text compare per frame, so the clock is right on
/// the frame the card opens.
pub(crate) fn show_pane_clock(
    clock: Option<Res<WorldClock>>,
    chart: Option<Res<Chart>>,
    mut q_clock: Query<&mut Text, With<InterfacePaneClock>>,
    mut q_slot: Query<&mut Node, With<InterfacePaneClockSlot>>,
) {
    let (Ok(mut text), Ok(mut slot)) = (q_clock.single_mut(), q_slot.single_mut()) else {
        return;
    };
    let armed = chart.is_some_and(|chart| !chart.is_empty());
    let shown = clock
        .filter(|_| armed)
        .map(|clock| play_time_text(clock.play_seconds))
        .unwrap_or_default();
    let display = if shown.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    if slot.display != display {
        slot.display = display;
    }
    if text.0 != shown {
        text.0 = shown;
    }
}

/// The digits of the player balance in the title row, with a dim ` cr`
/// span, left of the play clock.
#[derive(Component)]
pub(crate) struct InterfacePaneBalance;

/// The `Name` of the title row's player balance, for tests and captures.
pub const INTERFACE_PANE_BALANCE: &str = "InterfacePaneBalance";

/// The gain the title row's balance counts up to, `+1,460`, left of the
/// balance. It stands out of the row's flow, over the rule's end and the
/// mode tags, which hide while it shows. Empty while no count runs.
#[derive(Component)]
pub(crate) struct InterfacePaneGain;

/// The `Name` of the title row's gain figure, for tests and captures.
pub const INTERFACE_PANE_GAIN: &str = "InterfacePaneGain";

/// Real seconds the title row's balance takes to count up to a gain.
const BALANCE_COUNT_SECS: f32 = 0.8;

/// Real seconds the gain figure shows, from the start of its count.
const BALANCE_GAIN_SECS: f32 = 2.5;

/// The most real time one frame steps a count by, in seconds. The frame
/// after a hand-in rebuilds the Jobs pane body; a frame as long as the count
/// would otherwise show its end only.
const BALANCE_COUNT_STEP_MAX_SECS: f32 = 0.1;

/// One count of the title row's balance: the figure rises from `from_cr` to
/// `to_cr`, and `gain_cr` shows beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BalanceCount {
    /// The figure the head showed when the count began.
    from_cr: u64,
    /// The true balance the count ends on.
    to_cr: u64,
    /// Real seconds since the count began, stepped by at most
    /// [`BALANCE_COUNT_STEP_MAX_SECS`] a frame.
    age_secs: f32,
}

impl BalanceCount {
    /// The figure to show now: an ease-out from `from_cr` that reaches
    /// `to_cr` at [`BALANCE_COUNT_SECS`] and never exceeds it.
    fn shown_cr(&self) -> u64 {
        let left = 1.0 - (self.age_secs / BALANCE_COUNT_SECS).clamp(0.0, 1.0);
        if left <= 0.0 {
            return self.to_cr;
        }
        let span = (self.to_cr - self.from_cr) as f64;
        let risen = span * (1.0 - f64::from(left).powi(3));
        (self.from_cr + risen as u64).min(self.to_cr)
    }

    /// The gain shown beside the balance: all the head counts up by, so the
    /// two figures agree whatever else paid the player in the frame the count
    /// began.
    fn gain_cr(&self) -> u64 {
        self.to_cr - self.from_cr
    }

    /// Whether the count and the gain's dwell are both over.
    fn is_over(&self) -> bool {
        self.age_secs >= BALANCE_GAIN_SECS
    }
}

/// What the title row's balance slot and gain slot show this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BalanceFigures {
    /// The balance figure.
    balance_cr: u64,
    /// The gain beside it, while a count or its dwell runs.
    gain_cr: Option<u64>,
}

/// The title row's balance count-up: a gain the player was just paid shows
/// as the balance rising to the true figure over [`BALANCE_COUNT_SECS`], with
/// `+<gain>` beside it for [`BALANCE_GAIN_SECS`] in all.
///
/// A caller pays the player ship first and calls [`raise`](Self::raise) in
/// the same frame; [`show_pane_balance`] does the rest. The count runs on
/// real time: the interface holds virtual time. The gain is the true balance
/// when the count starts less the figure the head showed, so it holds every
/// credit that reached the player in that frame (a scenario grant beside a
/// job reward) and always equals what the head counts up by. The head always
/// ends on the true balance:
///
/// - A balance change with no count raised (a purchase, a fee) ends a running
///   count at once and shows the true balance.
/// - A count raised during a count starts a new one from the figure shown;
///   its gain holds what the first count had left.
/// - The count ends with the title row: a closed interface runs none, and a
///   count raised while it is closed shows nothing when it opens.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct BalanceCountUp {
    /// Whether a count was raised since [`show_pane_balance`] last ran.
    raised: bool,
    /// The running count, kept through the gain's dwell.
    count: Option<BalanceCount>,
    /// The balance figure the title row shows, or `None` while it shows none.
    shown_cr: Option<u64>,
}

impl BalanceCountUp {
    /// Count the title row's balance up to the player's balance and show
    /// the rise beside it. Only a job or a goal step reward raises one: any
    /// other credit change alone shows the true balance at once.
    pub fn raise(&mut self) {
        self.raised = true;
    }

    /// The gain the title row shows beside the balance, while a count or its
    /// dwell runs.
    pub fn gain_cr(&self) -> Option<u64> {
        self.count.map(|count| count.gain_cr())
    }

    /// Whether the balance figure is still short of the true balance.
    pub fn is_counting(&self) -> bool {
        self.count
            .is_some_and(|count| count.shown_cr() < count.to_cr)
    }

    /// Advance one frame of `delta_secs` real seconds against the true
    /// balance `true_cr`, and give what the title row shows.
    fn step(&mut self, true_cr: u64, delta_secs: f32) -> BalanceFigures {
        if core::mem::take(&mut self.raised) {
            // A figure at or above the true balance has nothing to count
            // up to: the gain was spent in the frame that paid it.
            let from_cr = self.shown_cr.unwrap_or(true_cr);
            self.count = (from_cr < true_cr).then_some(BalanceCount {
                from_cr,
                to_cr: true_cr,
                age_secs: 0.0,
            });
        } else if let Some(count) = &mut self.count {
            count.age_secs += delta_secs.min(BALANCE_COUNT_STEP_MAX_SECS);
            if count.to_cr != true_cr || count.is_over() {
                self.count = None;
            }
        }
        let balance_cr = self.count.map_or(true_cr, |count| count.shown_cr());
        self.shown_cr = Some(balance_cr);
        BalanceFigures {
            balance_cr,
            gain_cr: self.gain_cr(),
        }
    }
}

/// Write the player ship's [`ShipCredits`] into the title row, or the figure
/// a [`BalanceCountUp`] count stands at with its gain beside it, and hide the
/// balance figure while there is not exactly one player ship root. A shown
/// gain hides the mode tags it stands over; the rule stays, cut short by the
/// gain's background. Runs with the pane shut too, as [`show_pane_clock`]
/// does.
pub(crate) fn show_pane_balance(
    time: Res<Time<Real>>,
    mut count_up: ResMut<BalanceCountUp>,
    q_player: Query<&ShipCredits, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut q_balance: Query<(&mut Text, &ChildOf), With<InterfacePaneBalance>>,
    mut q_gain: Query<&mut Text, (With<InterfacePaneGain>, Without<InterfacePaneBalance>)>,
    mut q_row: Query<&mut Node>,
    mut q_under_gain: Query<&mut Visibility, With<InterfaceModeTags>>,
) {
    let Ok((mut text, child_of)) = q_balance.single_mut() else {
        // The title row is gone: its count ends with it, and a gain raised
        // with the interface shut starts none.
        count_up.set_if_neq(BalanceCountUp::default());
        return;
    };
    let mut row = q_row
        .get_mut(child_of.parent())
        .expect("the balance digits sit in their credit figure row");
    let credits = q_player.single().ok();
    let display = if credits.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if row.display != display {
        row.display = display;
    }
    let figures = credits.map(|credits| count_up.step(credits.0.into(), time.delta_secs()));
    if figures.is_none() {
        count_up.set_if_neq(BalanceCountUp::default());
    }
    if let Some(figures) = figures {
        let shown = cr_digits(figures.balance_cr);
        if text.0 != shown {
            text.0 = shown;
        }
    }
    let gain = figures
        .and_then(|figures| figures.gain_cr)
        .map(|gain_cr| format!("+{}", cr_digits(gain_cr)))
        .unwrap_or_default();
    let under = if gain.is_empty() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut q_under_gain {
        visibility.set_if_neq(under);
    }
    let mut gain_text = q_gain
        .single_mut()
        .expect("the title row with a balance has its gain");
    if gain_text.0 != gain {
        gain_text.0 = gain;
    }
}

/// Build the card on a fresh root, and on a pane change replace only the
/// body's children.
///
/// The top row, its pane tabs and the card are spawned once per root. A
/// switch moves [`Selected`] to the shown pane's
/// tab in place, writing only a difference: a tab click has already moved it
/// through `button_on_setting`, a keyboard or pad switch has not.
///
/// # Panics
///
/// Debug builds only: when the shown pane is one the run's features hide. A
/// link or a key that set it is a bug.
pub(crate) fn rebuild_interface_body(
    mut commands: Commands,
    pane: Res<InterfacePaneType>,
    icons: Res<InterfaceIcons>,
    features: Option<Res<InterfaceFeatures>>,
    q_root: Query<(Entity, Ref<InterfaceRootMarker>)>,
    q_body: Query<Entity, With<InterfacePaneBody>>,
    q_tab: Query<(Entity, &ButtonValue<InterfacePaneType>, Has<Selected>)>,
) {
    let Ok((root, marker)) = q_root.single() else {
        return;
    };
    debug_assert!(
        InterfaceFeatures::shown(features.as_deref(), pane.feature()),
        "the interface shows the {:?} pane, which the run's features hide",
        *pane
    );
    if marker.is_added() {
        spawn_interface_card(&mut commands, root, *pane, &icons, features.as_deref());
        return;
    }
    if !pane.is_changed() {
        return;
    }
    let pane = *pane;
    let body = q_body
        .single()
        .expect("an interface root that is not new has its card and pane body");
    commands.entity(body).despawn_children();
    commands
        .entity(body)
        .with_children(|body| pane_body(body, pane, &icons));

    for (tab, value, selected) in &q_tab {
        match (value.0 == pane, selected) {
            (true, false) => {
                commands.entity(tab).insert(Selected);
            }
            (false, true) => {
                commands.entity(tab).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// The top row and the card under `root`: the row with the pane tabs, and
/// the card with the body of `pane`.
fn spawn_interface_card(
    commands: &mut Commands,
    root: Entity,
    pane: InterfacePaneType,
    icons: &InterfaceIcons,
    features: Option<&InterfaceFeatures>,
) {
    commands.entity(root).with_children(|root| {
        root.spawn((
            InterfacePaneHead,
            Name::new("InterfacePaneHead"),
            Node {
                width: percent(100),
                height: px(metrics::CONTROL_H),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_S),
                ..default()
            },
        ))
        .with_children(|head| spawn_head_row(head, pane, features));
        root.spawn((
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                width: percent(100),
                ..panel_node()
            },
            panel(),
        ))
        .with_children(|card| {
            card.spawn((
                InterfacePaneBody,
                Node {
                    flex_grow: 1.0,
                    min_height: px(0),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(metrics::GAP_L),
                    padding: UiRect::all(px(metrics::GAP_L)),
                    ..default()
                },
            ))
            .with_children(|body| pane_body(body, pane, icons));
        });
    });
}

/// The top row's parts, left to right: the tabs of the shown panes, the
/// rule, the mode tags, the balance with the gain before it, the clock, the
/// next-pane hint while more than one pane shows, and Close.
fn spawn_head_row(
    head: &mut ChildSpawnerCommands,
    pane: InterfacePaneType,
    features: Option<&InterfaceFeatures>,
) {
    head.spawn((InterfaceTabStrip, tab_strip()))
        .with_children(|strip| {
            for (value, label) in InterfacePaneType::shown(features) {
                let mut option = strip.spawn((
                    tab(label, false),
                    ButtonValue(value),
                    ButtonCueType::Owned,
                    Name::new(tab_name(label)),
                ));
                option.observe(on_interface_tab_click);
                if value == pane {
                    option.insert(Selected);
                }
            }
        });
    head.spawn(head_rule());
    // The one part that gives way after the rule: it shrinks to zero, and a
    // tag that does not fit wraps to a second line its one-tag height clips.
    head.spawn((
        InterfaceModeTags::default(),
        Name::new(INTERFACE_MODE_TAGS),
        Node {
            height: px(metrics::TAG_H),
            min_width: px(0),
            flex_shrink: 1.0,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::FlexEnd,
            align_content: AlignContent::FlexStart,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            row_gap: px(metrics::GAP_S),
            overflow: Overflow::clip(),
            ..default()
        },
    ));
    head.spawn(head_gap());
    head.spawn((
        Node {
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|slot| {
        slot.spawn((
            value_unit(cr_digits(0), "cr"),
            InterfacePaneBalance,
            Name::new(INTERFACE_PANE_BALANCE),
            Pickable::IGNORE,
        ));
        slot.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: percent(100),
                top: px(0),
                bottom: px(0),
                margin: UiRect::right(px(HEAD_GROUP_GAP)),
                padding: UiRect::left(px(HEAD_RULE_MARGIN)),
                align_items: AlignItems::Center,
                ..default()
            },
            // The screen background under the gain cuts the rule short of
            // it, as the rule's margin does beside the mode tags.
            BackgroundColor(Color::NONE),
            ThemedFill::new(UiColorType::Background),
            Pickable::IGNORE,
        ))
        .with_children(|anchor| {
            anchor.spawn((
                InterfacePaneGain,
                Name::new(INTERFACE_PANE_GAIN),
                text_toned("", TextRole::Value, UiColorType::Nominal),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                Pickable::IGNORE,
            ));
        });
    });
    head.spawn((
        InterfacePaneClockSlot,
        Node {
            display: Display::None,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            ..default()
        },
    ))
    .with_children(|slot| {
        slot.spawn(head_gap());
        slot.spawn((
            InterfacePaneClock,
            Name::new(INTERFACE_PANE_CLOCK),
            text("", TextRole::Label),
            TextLayout::new(Justify::Right, LineBreak::NoWrap),
        ));
    });
    if InterfacePaneType::shown(features).count() < 2 {
        head.spawn(head_gap());
        spawn_close_button(head);
        return;
    }
    head.spawn((
        InterfaceNextHint,
        Name::new("InterfaceNextHint"),
        Node {
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            flex_shrink: 0.0,
            ..default()
        },
    ))
    .with_children(|hint| {
        hint.spawn(head_gap());
        hint.spawn((InterfaceNextKey, key_chip("")));
        hint.spawn((
            text("Next", TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
        ));
    });
    head.spawn(head_gap());
    spawn_close_button(head);
}

/// The Close button at the right end of the top row.
fn spawn_close_button(head: &mut ChildSpawnerCommands) {
    head.spawn((
        InterfaceCloseButton,
        Name::new("InterfaceClose"),
        button(ButtonSpec::control("Close").key("")),
        // Closing plays the interface toggle's blip.
        ButtonCueType::Owned,
    ))
    .observe(on_interface_close_click);
}

/// The node of a pane card: a column, [`metrics::GAP_L`] padding inside a
/// [`BORDER_W`] border, [`metrics::GAP`] between its rows.
pub(crate) fn card_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(metrics::GAP),
        padding: UiRect::all(px(metrics::GAP_L)),
        border: UiRect::all(px(BORDER_W)),
        ..default()
    }
}

/// The body of `pane`.
fn pane_body(body: &mut ChildSpawnerCommands, pane: InterfacePaneType, icons: &InterfaceIcons) {
    match pane {
        InterfacePaneType::Map => map_body(body, icons),
        InterfacePaneType::Hull => hull_body(body, icons),
        InterfacePaneType::Inventory => inventory_body(body, icons),
        InterfacePaneType::Jobs => jobs_body(body),
        InterfacePaneType::Ships => ships_body(body),
        InterfacePaneType::Stations => stations_body(body),
        InterfacePaneType::Production => production_body(body),
        InterfacePaneType::Research => research_body(body),
        InterfacePaneType::Factions => factions_body(body),
        InterfacePaneType::Comms => comms_body(body),
    }
}

/// The `Name` of the title-row tab labelled `label`: `InterfaceTabJobs`.
pub(crate) fn tab_name(label: &str) -> String {
    format!("InterfaceTab{label}")
}

/// Click once when a tab that is not the shown pane is activated. The
/// shown pane's tab carries [`Selected`] until the switch's commands apply, so
/// a click on it changes nothing and stays silent.
fn on_interface_tab_click(
    activate: On<Activate>,
    q_tab: Query<Has<Selected>, With<ButtonValue<InterfacePaneType>>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if q_tab.get(activate.entity) == Ok(false) {
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// How a pane action ended: which cue it plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ActionOutcomeType {
    /// The action went through.
    Done,
    /// The action went through and paid the player a job or goal step reward.
    Paid,
    /// The action changed nothing.
    Refused,
}

/// Play the one cue an action outcome gets, if the sound bank has loaded:
/// the interface click for Done, the payout cue for Paid, the deny buzz for
/// Refused. A button whose outcome plays this does not click on press, so one
/// action is one sound.
pub(crate) fn play_outcome_cue(
    commands: &mut Commands,
    bank: Option<&SoundBank<UiSfx>>,
    outcome: ActionOutcomeType,
) {
    let Some(bank) = bank else {
        return;
    };
    let (cue, category) = match outcome {
        ActionOutcomeType::Done => (UiSfx::MenuSelect, SoundCategoryType::UiClick),
        ActionOutcomeType::Paid => (UiSfx::Payout, SoundCategoryType::UiConfirm),
        ActionOutcomeType::Refused => (UiSfx::EditorDeny, SoundCategoryType::UiError),
    };
    commands.trigger(PlaySound::ui(bank.get(cue), category));
}

/// The cue a pane's last action owes. Each pane that reports an action holds
/// one in its runtime resource. The pane shows no result text: the changed
/// state is the result, and the cue is its only other trace.
#[derive(Default, Debug)]
pub struct ActionCue {
    /// Set by [`raise`](Self::raise), taken by [`tick`](Self::tick) once it
    /// plays. It waits for the sound bank, so a result raised before the bank
    /// lands is heard, not lost; it plays once whether or not the pane body
    /// stands.
    pending: Option<ActionOutcomeType>,
}

impl ActionCue {
    /// The cue not yet played, if any.
    pub fn pending(&self) -> Option<ActionOutcomeType> {
        self.pending
    }

    /// Queue `outcome`'s cue. A second result the same frame replaces the
    /// first, so one frame plays at most one cue.
    pub(crate) fn raise(&mut self, outcome: ActionOutcomeType) {
        self.pending = Some(outcome);
    }

    /// Play the owed cue once `bank` is present.
    pub(crate) fn tick(&mut self, bank: Option<&SoundBank<UiSfx>>, commands: &mut Commands) {
        if bank.is_some() {
            if let Some(outcome) = self.pending.take() {
                play_outcome_cue(commands, bank, outcome);
            }
        }
    }
}

/// A verb named `name` built from `spec`, under `gate`. The caller observes
/// `On<Activate>` on the result. Its action can be refused, so the action's
/// result plays the cue, not the press.
pub(crate) fn gated_verb<'a>(
    parent: &'a mut ChildSpawnerCommands,
    name: String,
    spec: ButtonSpec,
    gate: VerbGate,
) -> EntityCommands<'a> {
    parent.spawn((Name::new(name), button(spec), ButtonCueType::Owned, gate))
}

/// Make a verb span its block, as a detail panel's transaction verbs do:
/// pass it to `entry::<Node>().and_modify`.
pub(crate) fn full_width(mut node: Mut<Node>) {
    node.width = percent(100);
}

/// A pane's 3D view: the node its scene image fills and its blips ride on.
/// It takes what the side panel leaves of the row.
pub(crate) fn viewport_node() -> Node {
    Node {
        flex_grow: 1.0,
        flex_basis: px(0),
        min_width: px(0),
        min_height: px(0),
        position_type: PositionType::Relative,
        overflow: Overflow::clip(),
        ..default()
    }
}

/// The row a viewer pane splits into its view and its side panel.
pub(crate) fn view_split() -> Node {
    Node {
        flex_grow: 1.0,
        min_height: px(0),
        flex_direction: FlexDirection::Row,
        column_gap: px(metrics::GAP_L),
        ..default()
    }
}

/// One view hint of a key a pane answers to, read from the live
/// [`InputBindings`] by [`refresh_pane_input_hints`]: a verb and the actions
/// whose keyboard binds it names. One node per hint, so a wrapping row breaks
/// between hints and never between a key and its verb.
#[derive(Component)]
pub(crate) struct PaneInputHint {
    verb: &'static str,
    actions: &'static [&'static str],
    /// A key the pane reads raw, outside [`InputBindings`], named after the
    /// bound keys; `None` names the bound keys only.
    raw_key: Option<&'static str>,
    when: HintWhenType,
    /// It shares a [`PaneHintSlot`] with the hints it swaps with: it hides
    /// by `Visibility` and keeps its room, so the slot holds its width.
    slotted: bool,
}

/// One place in a view hint row that hints taking turns share, as wide as
/// the widest of them, so a swap moves no other hint. It leaves the row
/// while none of its `when`s holds.
#[derive(Component)]
pub(crate) struct PaneHintSlot(Vec<HintWhenType>);

/// When a view hint shows: only while its key or gesture does something,
/// so the hint row is one short line of what applies now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HintWhenType {
    /// Shown always.
    Always,
    /// Shown only while a part is in hand.
    Placing,
    /// Shown only while no part is in hand.
    Selecting,
    /// Shown only while the Hull pane's ship is docked at a station that
    /// refits, where a picked part can be placed.
    Refitting,
    /// Shown only while the selected section has repairable damage.
    Repairable,
    /// Shown only while the selected section takes a binding.
    Rebindable,
    /// Shown only while the selected section can be deleted.
    Deletable,
    /// Shown only while the Map shows live contacts, not the chart, and can
    /// switch to the chart ([`sectors_shown`]).
    MapContacts,
    /// Shown only while the Map shows the sector chart.
    MapChart,
}

/// A pointer gesture in a view hint row: the raw click, drag or wheel a
/// viewer reads outside [`InputBindings`], with when it shows.
#[derive(Component)]
pub(crate) struct PanePointerHint(HintWhenType);

/// One view hint: a verb, the actions whose keys it names, a raw key named
/// after them, and when it shows.
pub(crate) type PaneKeyHint = (
    &'static str,
    &'static [&'static str],
    Option<&'static str>,
    HintWhenType,
);

/// The keys the Map view's hint overlay names. Every name must be
/// registered. The selection-step and layer keys stay bound but unlisted:
/// the layer stepper's buttons carry the layer keys.
const MAP_KEY_HINTS: &[PaneKeyHint] = &[
    (
        "Move",
        &[
            "viewer_pan_forward",
            "viewer_pan_left",
            "viewer_pan_back",
            "viewer_pan_right",
        ],
        None,
        HintWhenType::Always,
    ),
    (
        "Turn",
        &["viewer_orbit_left", "viewer_orbit_right"],
        None,
        HintWhenType::Always,
    ),
    (
        "Tilt",
        &["viewer_orbit_up", "viewer_orbit_down"],
        None,
        HintWhenType::Always,
    ),
    ("Reframe", &["viewer_reframe"], None, HintWhenType::Always),
    ("Go to", &["map_goto"], None, HintWhenType::Always),
];

/// The Map's view switch hint: `Sectors` in the Local view and `Local` in
/// the Sectors view, in one [`PaneHintSlot`] after [`MAP_KEY_HINTS`].
const MAP_VIEW_HINTS: &[PaneKeyHint] = &[
    ("Sectors", &["map_chart"], None, HintWhenType::MapContacts),
    ("Local", &["map_chart"], None, HintWhenType::MapChart),
];

/// The pointer gestures the Map view reads raw, outside [`InputBindings`].
const MAP_POINTER_HINTS: &[(&str, HintWhenType)] = &[
    ("Wheel zoom", HintWhenType::Always),
    ("Right-drag orbit", HintWhenType::Always),
];

/// The keys the Hull pane answers to. Every name must be registered. The
/// view keys, the mate overlay and the reframe stay bound but unlisted: the
/// hint row names the keys that act on the selection or the part in hand, and
/// the Fit and Reset buttons sit beside it.
pub(crate) const SHIP_KEY_HINTS: &[PaneKeyHint] = &[
    ("Pick part", &["hull_pick"], None, HintWhenType::Refitting),
    (
        "Roll part",
        &["hull_part_roll"],
        None,
        HintWhenType::Placing,
    ),
    (
        "Cycle socket",
        &["hull_part_socket"],
        None,
        HintWhenType::Placing,
    ),
    // Q over empty space or Esc empties the hand (ghost.rs `pick_hull_part`,
    // terminal/input.rs `close_surface_from_menu_keys`); Esc stays off the
    // registry.
    (
        "Put away",
        &["hull_pick"],
        Some("Esc"),
        HintWhenType::Placing,
    ),
    (
        "Select",
        &["viewer_prev", "viewer_next"],
        None,
        HintWhenType::Always,
    ),
    ("Repair", &["hull_repair"], None, HintWhenType::Repairable),
    ("Rebind", &["hull_rebind"], None, HintWhenType::Rebindable),
    // The keycap already reads `Delete`.
    ("Remove", &["hull_delete"], None, HintWhenType::Deletable),
];

/// The pointer gestures the Hull view reads raw, outside [`InputBindings`]:
/// a left click selects or places the part in hand, the right button drags
/// the orbit and the wheel zooms.
pub(crate) const SHIP_POINTER_HINTS: &[(&str, HintWhenType)] = &[
    ("Click select", HintWhenType::Selecting),
    ("Click place", HintWhenType::Placing),
    ("Right-drag look", HintWhenType::Always),
    ("Wheel zoom", HintWhenType::Always),
];

/// Write each view hint from the live bindings, for the device the player
/// pressed last, when the hint is new or the bindings or the device change,
/// so a rebind or a pad press moves the hint with the key.
///
/// # Panics
///
/// When a hint names an action [`InputBindings`] does not register: the hint
/// tables and [`interface_bindings`](nova_hud::prelude::interface_bindings) are
/// one vocabulary, and a hint for a missing action would name no key.
pub(crate) fn refresh_pane_input_hints(
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    mut q_hint: Query<(Ref<PaneInputHint>, &mut Text)>,
) {
    for (hint, mut text) in &mut q_hint {
        if !hint.is_added() && !bindings.is_changed() && !device.is_changed() {
            continue;
        }
        let keys = hint
            .actions
            .iter()
            .map(|name| {
                bindings
                    .get(name)
                    .unwrap_or_else(|| panic!("view hint names `{name}`, which is not registered"))
                    .hint_display(*device)
            })
            .chain(hint.raw_key.map(str::to_owned))
            .collect::<Vec<_>>()
            .join("/");
        let value = format!("{keys} {}", hint.verb);
        if text.0 != value {
            text.0 = value;
        }
    }
}

/// Show each view hint by its [`HintWhenType`], from the part in hand,
/// what the Hull pane cached for its selection and its dock, whether the
/// Map shows its chart, and whether it can.
pub(crate) fn show_pane_input_hints(
    held: Option<Res<HeldPart>>,
    ship: Option<Res<HullRuntime>>,
    map: Option<Res<MapRuntime>>,
    (features, edge): (Option<Res<InterfaceFeatures>>, Option<Res<ChartSectorEdge>>),
    mut q_key: Query<(&PaneInputHint, &mut Node, &mut Visibility), Without<PanePointerHint>>,
    mut q_pointer: Query<(&PanePointerHint, &mut Node), Without<PaneInputHint>>,
    mut q_slot: Query<
        (&PaneHintSlot, &mut Node),
        (Without<PaneInputHint>, Without<PanePointerHint>),
    >,
) {
    let placing = held.is_some_and(|held| held.0.is_some());
    let ship = ship.as_deref();
    // The chart view selects by click.
    let contacts = map.as_ref().is_some_and(|map| !map.chart)
        && sectors_shown(features.as_deref(), edge.as_deref());
    let chart = map.is_some_and(|map| map.chart);
    let shown = |when: HintWhenType| match when {
        HintWhenType::Always => true,
        HintWhenType::Placing => placing,
        HintWhenType::Selecting => !placing,
        HintWhenType::Refitting => ship.is_some_and(|ship| ship.refits),
        HintWhenType::Repairable => ship.is_some_and(|ship| ship.panel_repairable),
        HintWhenType::Rebindable => ship.is_some_and(|ship| ship.panel_rebind_enabled),
        HintWhenType::Deletable => {
            ship.is_some_and(|ship| matches!(ship.delete_verdict(), Some(Ok(_))))
        }
        HintWhenType::MapContacts => contacts,
        HintWhenType::MapChart => chart,
    };
    for (slot, mut node) in &mut q_slot {
        let display = if slot.0.iter().any(|when| shown(*when)) {
            Display::Grid
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (hint, _, mut visibility) in q_key.iter_mut().filter(|(hint, ..)| hint.slotted) {
        visibility.set_if_neq(if shown(hint.when) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let nodes = q_key
        .iter_mut()
        .filter(|(hint, ..)| !hint.slotted)
        .map(|(hint, node, _)| (hint.when, node))
        .chain(q_pointer.iter_mut().map(|(hint, node)| (hint.0, node)));
    for (when, mut node) in nodes {
        let display = if shown(when) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Spawn a row over a 3D view: one hint per entry of `keys`, then the
/// `swap` hints in one [`PaneHintSlot`] when there are any, then the
/// `pointers` gestures. A hint that waits for its state starts hidden
/// ([`show_pane_input_hints`]). The row lets clicks through to the view.
pub(crate) fn spawn_pane_hints(
    parent: &mut ChildSpawnerCommands,
    keys: &'static [PaneKeyHint],
    swap: &'static [PaneKeyHint],
    pointers: &'static [(&'static str, HintWhenType)],
) {
    let display = |when| {
        if when == HintWhenType::Always {
            Display::Flex
        } else {
            Display::None
        }
    };
    let hint = |(verb, actions, raw_key, when): PaneKeyHint, slotted| PaneInputHint {
        verb,
        actions,
        raw_key,
        when,
        slotted,
    };
    parent
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP_L),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            for &key in keys {
                row.spawn((
                    hint(key, false),
                    text("", TextRole::Body),
                    Node {
                        display: display(key.3),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            if !swap.is_empty() {
                // Every swap hint stands in the slot's one grid cell, so
                // the cell is as wide as the widest.
                row.spawn((
                    PaneHintSlot(swap.iter().map(|key| key.3).collect()),
                    Node {
                        display: Display::None,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|slot| {
                    for &key in swap {
                        slot.spawn((
                            hint(key, true),
                            text("", TextRole::Body),
                            Node {
                                grid_row: GridPlacement::start(1),
                                grid_column: GridPlacement::start(1),
                                ..default()
                            },
                            Visibility::Hidden,
                            Pickable::IGNORE,
                        ));
                    }
                });
            }
            for &(pointer, when) in pointers {
                row.spawn((
                    PanePointerHint(when),
                    text(pointer, TextRole::Label),
                    Node {
                        display: display(when),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
        });
}

/// The map: the view with its overlays (the view switch, the layer
/// stepper, Reframe, the legend and the hints), and the detail panel beside
/// it. No footer: the overlays carry what the footer did.
fn map_body(body: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    body.spawn(view_split()).with_children(|split| {
        split
            .spawn((
                MapViewportMarker,
                Name::new("MapViewport"),
                viewport_node(),
                ImageNode::default(),
            ))
            .with_children(|view| {
                spawn_map_overlays(view, |hints| {
                    spawn_pane_hints(hints, MAP_KEY_HINTS, MAP_VIEW_HINTS, MAP_POINTER_HINTS);
                });
            })
            .observe(on_map_viewport_click);
        spawn_map_panel(split, icons);
    });
}

/// Vertical padding of a label plate over a 3D view, in logical px. Off the
/// spacing scale: the plate stands over the scene, and one px clears its text
/// from its edge without covering more of the view.
const VIEW_LABEL_PAD_Y: f32 = 1.0;

/// The padding of a label plate over a 3D view: a blip's code, a chart
/// mark's name.
pub(crate) fn view_label_pad() -> UiRect {
    UiRect::axes(px(metrics::GAP_S), px(VIEW_LABEL_PAD_Y))
}

/// Side of a legend's icon, in logical px: one size in the Map, the chart and
/// the Hull legend.
pub(crate) const LEGEND_ICON_PX: f32 = 16.0;

/// One icon and its word in a legend.
pub(crate) fn legend_entry() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP_S),
        ..default()
    }
}

/// One part tile: its category glyph, `count` (`+3`, `2/23` or `23`) and its
/// name. The Inventory strip block draws it.
///
/// # Panics
///
/// On a part id the catalog does not hold.
pub(crate) fn spawn_part_tile(
    row: &mut ChildSpawnerCommands,
    icons: &InterfaceIcons,
    items: &GameItems,
    item: &ItemDesignId,
    count: &str,
    count_tone: UiColorType,
) {
    let design = items.design(item);
    row.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP_S),
        ..default()
    })
    .with_children(|tile| {
        tile.spawn(icon_node(
            icons.item_categories.icon(design.category),
            design.category.tone(),
            18.0,
        ));
        tile.spawn((
            text_toned(count, TextRole::Value, count_tone),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
        ));
        tile.spawn((
            text_toned(&design.name, TextRole::Label, UiColorType::TextBody),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
        ));
    });
}

/// Raise the viewer contexts to match the interface: `Viewer` while the
/// interface owns the screen, and the shown pane's own `InterfacePane` context.
/// Both drop under the command modal, where the keyboard is typing.
pub(crate) fn sync_nova_os_contexts(
    pause: Option<Res<State<PauseStates>>>,
    pane: Res<InterfacePaneType>,
    mut active: ResMut<ActiveContexts>,
) {
    let open = pause.is_some_and(|state| *state.get() == PauseStates::Interface);
    ActiveContexts::sync(&mut active, ActionContext::Viewer, open);
    for (each, _) in InterfacePaneType::ALL {
        ActiveContexts::sync(
            &mut active,
            ActionContext::InterfacePane(each.context_id()),
            open && *pane == each,
        );
    }
}

/// Hold the clocks while the command modal is open, and while the TAB interface
/// is open and the player has it stop time ([`InterfaceTimeType`]).
/// `InterfacePlugin` adds it; a harness without that plugin adds it itself.
///
/// Here, not in the menu: an app without `NovaMenuPlugin` (every example
/// built with game plugins) must hold its clocks the same way.
pub fn add_interface_clock_hold(app: &mut App) {
    for surface in [PauseStates::Interface, PauseStates::Commands] {
        app.add_systems(OnEnter(surface), settle_interface_clock_hold);
        app.add_systems(OnExit(surface), release_clocks_for_interface);
    }
}

/// Take or drop [`FreezeOwner::Interface`] for the surface just opened. Both
/// share the owner, so a hop between two that stop the world re-takes a hold
/// that was never dropped, and a close of the command modal back onto an
/// interface the world runs behind drops it.
///
/// GAMEPLAY only. `;` opens the command modal over the main menu as well, and
/// what runs behind it there is the menu's own ambience backdrop - a cinematic
/// the modal is drawn over, not a game the player is being kept out of.
/// Stopping it would leave the front door on a still frame for as long as the
/// modal is up. `Playing` is the whole of what the modal freezes, the editor's
/// build mode included.
fn settle_interface_clock_hold(
    game: Option<Res<State<GameStates>>>,
    pause: Res<State<PauseStates>>,
    interface: Option<Res<InterfaceTimeType>>,
    mut clocks: Clocks,
) {
    let interface = interface.map_or_else(InterfaceTimeType::default, |interface| *interface);
    let playing = game.is_none_or(|game| *game.get() == GameStates::Playing);
    if playing && !pause.get().world_runs(interface) {
        clocks.hold(FreezeOwner::Interface);
    } else {
        clocks.release(FreezeOwner::Interface);
    }
}

/// Drop the interface hold, unless the transition moves straight into the
/// other interface state, which settles the hold itself: no frame runs in
/// between.
fn release_clocks_for_interface(
    mut transitions: MessageReader<StateTransitionEvent<PauseStates>>,
    mut clocks: Clocks,
) {
    let entered = transitions
        .read()
        .last()
        .and_then(|transition| transition.entered);
    if matches!(
        entered,
        Some(PauseStates::Interface | PauseStates::Commands)
    ) {
        return;
    }
    clocks.release(FreezeOwner::Interface);
}

#[cfg(test)]
mod tests;
