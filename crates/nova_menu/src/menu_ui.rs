//! The main menu itself: its list of entries, the windows they open and the
//! Sandbox / Exit handlers, plus the shared `OnEnter(Playing)` scenario start
//! they hand off to.

use bevy::{
    prelude::*,
    ui_widgets::{observe, Activate},
};
use nova_gameplay::prelude::*;
use nova_info::prelude::*;
use nova_interface::prelude::{InterfaceIcons, MenuIconType};
use nova_scenario::prelude::{OpenWorldSession, *};
use nova_training::prelude::{catalog_field_notes, FieldNoteRotation, TrainingCatalog};
use nova_ui::{
    screen::{
        details_pane, footer_back_slot, list_detail_screen, list_pane, overlay_root, scroll_bar,
        scroll_column, scroll_row, scroll_viewport,
    },
    theme,
    theme::UiColorType,
    widget::{
        metrics::{GAP, GAP_L, PANEL_PAD_MENU, TEXT_LABEL},
        panel, panel_head, segmented_container, segmented_option_fit, tile_row, PanelHeadType,
        Selected, ThemedRadius, ThemedText, ThemedTextShadow, TileRowSpec, UiText,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::{list_worlds, WorldListing, WorldSaveSession};

#[cfg(target_arch = "wasm32")]
use crate::world_setup::new_game_entry;
use crate::{
    achievements::{on_achievements, spawn_achievements_panel},
    menu_fit::MenuFitType,
    mods::{
        on_mods, on_mods_back, on_mods_tab, ModDetailsPanel, ModsActiveTab, ModsList, ModsPanel,
        ModsTab, ModsTabKind, SelectedModId,
    },
    scenarios::{
        on_scenarios, on_scenarios_back, NewGameScenario, ScenarioDetailsPanel, ScenariosList,
        ScenariosPanel, SelectedScenarioId,
    },
    settings::{
        build_settings_window, on_settings, on_settings_back, SettingsActiveTab, SettingsPanel,
        SETTINGS_PANEL_H, SETTINGS_PANEL_MAX_H_PCT, SETTINGS_PANEL_MAX_W, SETTINGS_PANEL_WIDTH_PCT,
    },
    training::{on_training, spawn_menu_aside, spawn_training_panel},
    widgets::{back_button, MenuScreen},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::{
    leave::{begin_leave, LeaveTarget},
    load_screen::{
        now_unix, on_load_back, spawn_play_entries, ContinueSlot, LoadPanel, LoadWorldDetails,
        LoadWorldList, WorldChecks,
    },
    world_setup::WorldsRoot,
};

/// Build the main menu: the list of entries on the right, every window it
/// opens, and the notice corner. On desktop Continue heads the list when the
/// worlds folder holds a readable save, naming the newest one. The folder is read
/// here for Continue only; `WorldListings` stays as it is, so the hidden Load
/// panel is not rebuilt. The checks of an earlier Load are dropped.
#[cfg_attr(
    not(target_arch = "wasm32"),
    expect(
        clippy::too_many_arguments,
        reason = "one system building every menu panel from the picker states and the worlds folder"
    )
)]
pub(crate) fn setup_menu_ui(
    mut commands: Commands,
    mut active_tab: ResMut<ModsActiveTab>,
    mut selected: ResMut<SelectedModId>,
    mut selected_scenario: ResMut<SelectedScenarioId>,
    active_settings_tab: Res<SettingsActiveTab>,
    catalog: Res<TrainingCatalog>,
    mut rotation: ResMut<FieldNoteRotation>,
    time: Res<Time<Real>>,
    icons: Res<InterfaceIcons>,
    #[cfg(not(target_arch = "wasm32"))] root: Res<WorldsRoot>,
    #[cfg(not(target_arch = "wasm32"))] roles: Res<GameStartRoles>,
    #[cfg(not(target_arch = "wasm32"))] mut checks: ResMut<WorldChecks>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    let saves = root
        .0
        .as_deref()
        .and_then(|root| list_worlds(root, &roles).ok())
        .unwrap_or_default();
    #[cfg(not(target_arch = "wasm32"))]
    checks.0.clear();
    spawn_menu_list(
        &mut commands,
        &icons,
        #[cfg(not(target_arch = "wasm32"))]
        &saves,
    );

    // The Settings overlay: hidden until the Settings button toggles it.
    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Settings Panel Root"),
            SettingsPanel,
            MenuScreen,
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Settings Panel"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        // A share of the window up to its own maximum, and a
                        // FIXED height so the panel does not resize under the
                        // pointer when a tab with fewer rows opens. Both caps
                        // keep it on screen on a small display; see
                        // `SETTINGS_PANEL_WIDTH_PCT`.
                        width: percent(SETTINGS_PANEL_WIDTH_PCT),
                        max_width: px(SETTINGS_PANEL_MAX_W),
                        height: px(SETTINGS_PANEL_H),
                        max_height: percent(SETTINGS_PANEL_MAX_H_PCT),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("Settings Title"),
                        panel_head("Settings", PanelHeadType::Inset, &["SAVED ON CHANGE"]),
                    ));
                    build_settings_window(
                        parent,
                        "Settings",
                        active_settings_tab.0,
                        (
                            Name::new("Settings Back Button"),
                            back_button("Back"),
                            observe(on_settings_back),
                        ),
                    );
                });
        });

    // The Mods screen: hidden until the Mods button toggles it. Both panes spawn
    // EMPTY; writing the two resources below marks them changed, which re-arms
    // refresh_mods_list/refresh_mod_details to fill them on the first Update frame
    // after entry - one population path for entry, tab switches and live catalog
    // changes alike.
    *active_tab = ModsActiveTab::default();
    selected.0 = None;

    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Mods Panel Root"),
            ModsPanel,
            MenuScreen,
            // The mods panel has its own Back button, so covering the menu list
            // loses nothing. Rendered z-order is only visually verifiable - the
            // component-presence test pins this.
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Mods Panel"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: percent(85),
                        height: percent(85),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("Mods Title"),
                        panel_head("Mods", PanelHeadType::Inset, &["DELTA-9"]),
                    ));
                    parent.spawn((
                        Name::new("Mods Content"),
                        list_detail_screen(
                            (
                                Name::new("Mods Left Pane"),
                                // The tabs over the list, not rows of one
                                // list: the heading gap takes the place of
                                // the pane's row gap.
                                Node {
                                    row_gap: px(GAP),
                                    ..list_pane()
                                },
                                children![
                                    (
                                        Name::new("Mods Tab Row"),
                                        // The same segmented bar the Settings
                                        // tabs use, with fit options: a
                                        // full-width option in a content-sized
                                        // bar wraps "Explore online" onto two
                                        // lines. setup resets ModsActiveTab to
                                        // Installed above, so the static
                                        // Selected marker matches it.
                                        segmented_container(),
                                        children![
                                            (
                                                Name::new("Installed Tab"),
                                                segmented_option_fit("Installed"),
                                                ModsTab(ModsTabKind::Installed),
                                                Selected,
                                                observe(on_mods_tab),
                                            ),
                                            (
                                                Name::new("Explore Online Tab"),
                                                segmented_option_fit("Explore online"),
                                                ModsTab(ModsTabKind::Explore),
                                                observe(on_mods_tab),
                                            ),
                                        ],
                                    ),
                                    (
                                        Name::new("Mods List"),
                                        ModsList,
                                        scroll_column(),
                                        scroll_viewport(),
                                    ),
                                ],
                            ),
                            (
                                Name::new("Mod Details Panel"),
                                ModDetailsPanel,
                                details_pane(),
                            ),
                        ),
                    ));

                    parent.spawn((
                        Name::new("Mods Footer"),
                        footer_back_slot((
                            Name::new("Mods Back Button"),
                            back_button("Back"),
                            observe(on_mods_back),
                        )),
                    ));
                });
        });

    // The Scenarios picker: hidden until the Scenarios button toggles it. Same
    // empty-panes-then-re-arm shape as the mods panel above, driven by resetting
    // SelectedScenarioId.
    selected_scenario.0 = None;

    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Scenarios Panel Root"),
            ScenariosPanel,
            MenuScreen,
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Scenarios Panel"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: percent(85),
                        height: percent(85),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("Scenarios Title"),
                        panel_head("Scenarios", PanelHeadType::Inset, &["PICK ONE"]),
                    ));
                    parent.spawn((
                        Name::new("Scenarios Content"),
                        list_detail_screen(
                            (
                                Name::new("Scenarios List"),
                                ScenariosList,
                                Node {
                                    overflow: Overflow::scroll_y(),
                                    ..list_pane()
                                },
                                scroll_viewport(),
                            ),
                            (
                                Name::new("Scenario Details Panel"),
                                ScenarioDetailsPanel,
                                details_pane(),
                            ),
                        ),
                    ));

                    parent.spawn((
                        Name::new("Scenarios Footer"),
                        footer_back_slot((
                            Name::new("Scenarios Back Button"),
                            back_button("Back"),
                            observe(on_scenarios_back),
                        )),
                    ));
                });
        });

    // The Load picker: hidden until the Load button toggles it. The Mods
    // panel's list-beside-details shape and panel head, with a wider list; the
    // Load button itself re-reads the worlds root on each open, so nothing
    // here needs to seed its resources.
    #[cfg(not(target_arch = "wasm32"))]
    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Load Panel Root"),
            LoadPanel,
            MenuScreen,
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Load Panel"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: percent(85),
                        height: percent(85),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("Load Title"),
                        panel_head("Load", PanelHeadType::Inset, &["SAVED WORLDS"]),
                    ));

                    parent.spawn((
                        Name::new("Load Content"),
                        list_detail_screen(
                            (
                                Name::new("Load World List"),
                                LoadWorldList,
                                // Wider than the shared split: the approved
                                // Load mock gives the details a third of the
                                // row and the list the rest.
                                Node {
                                    overflow: Overflow::scroll_y(),
                                    width: percent(66),
                                    ..list_pane()
                                },
                                scroll_viewport(),
                            ),
                            (
                                Name::new("Load World Details Panel"),
                                LoadWorldDetails,
                                details_pane(),
                            ),
                        ),
                    ));

                    parent.spawn((
                        Name::new("Load Footer"),
                        footer_back_slot((
                            Name::new("Load Back Button"),
                            back_button("Back"),
                            observe(on_load_back),
                        )),
                    ));
                });
        });

    // The Training handbook, reached from the `Lessons` row above, and the
    // bottom-left notice corner: the offer to fly the first mission on a fresh
    // install, and a field note. The offer is a one-off - once it is answered
    // the row is the way in - and the note is picked ONCE here, on menu entry,
    // because the corner is never reconciled and a note must not change while
    // the player is reading it.
    spawn_training_panel(&mut commands);
    spawn_achievements_panel(&mut commands);
    let notes = catalog_field_notes(&catalog);
    let note = rotation.pick(&notes, time.elapsed().subsec_nanos() as usize);
    spawn_menu_aside(&mut commands, note);
}

/// Marks the frame that holds the main-menu list and its shade.
/// [`sync_menu_aside`](crate::training::sync_menu_aside) hides it while a menu
/// window is open, so no window lies half over the list.
#[derive(Component)]
pub(crate) struct MenuListFrame;

/// The main-menu list: the title, the entries and the version, at the right
/// edge over a shade and with no box, so the scene behind it stays in view.
/// The title and the version stay fixed; the entries scroll when the window is
/// too short for them. [`fit_menu`](crate::menu_fit::fit_menu) sizes every
/// part.
///
/// The groups read `Continue`, `New Game`, `Load` | `Lessons`, `Scenarios`,
/// `Sandbox` | `Achievements`, `Mods`, `Settings` | `Exit`. On desktop `saves`
/// is the worlds folder read for Continue.
pub(crate) fn spawn_menu_list(
    commands: &mut Commands,
    icons: &InterfaceIcons,
    #[cfg(not(target_arch = "wasm32"))] saves: &[WorldListing],
) {
    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Menu List Frame"),
            MenuListFrame,
            MenuFitType::Frame,
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexEnd,
                ..default()
            },
        ))
        .with_children(|frame| {
            frame.spawn((
                Name::new("Menu List Shade"),
                MenuFitType::Shade,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(0),
                    bottom: px(0),
                    right: px(0),
                    max_width: percent(100),
                    ..default()
                },
                BackgroundGradient::default(),
                Pickable::IGNORE,
            ));
            frame.spawn((
                Name::new("Title"),
                MenuFitType::Title,
                UiText,
                Text::new("Nova Protocol"),
                TextLayout::new(Justify::Right, LineBreak::NoWrap),
                TextFont::default(),
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextBody),
                ThemedTextShadow::alpha(UiColorType::Text, 0.35),
                TextShadow {
                    color: Color::NONE,
                    offset: Vec2::ZERO,
                },
                Node {
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            frame
                .spawn((
                    Name::new("Menu Buttons Row"),
                    MenuFitType::List,
                    // As high as its entries, so the frame can centre it.
                    Node {
                        align_self: AlignSelf::FlexEnd,
                        flex_grow: 0.0,
                        max_width: percent(100),
                        ..scroll_row()
                    },
                ))
                .with_children(|row| {
                    row.spawn((
                        Name::new("Menu Buttons"),
                        MenuFitType::Groups,
                        scroll_column(),
                        scroll_viewport(),
                    ))
                    .with_children(|list| {
                        spawn_menu_entries(
                            list,
                            icons,
                            #[cfg(not(target_arch = "wasm32"))]
                            saves,
                        );
                    });
                    // In the frame's side padding, so the bar costs the
                    // entries no width when it shows.
                    row.spawn((Name::new("Menu Scroll Bar"), scroll_bar()))
                        .entry::<Node>()
                        .and_modify(|mut node| {
                            node.position_type = PositionType::Absolute;
                            node.top = px(0);
                            node.bottom = px(0);
                            node.right = px(-GAP_L);
                            node.margin = UiRect::ZERO;
                        });
                });
            frame.spawn((
                Name::new("Menu Footer"),
                UiText,
                Text::new(format!("v{APP_VERSION}")),
                TextFont {
                    font_size: FontSize::Px(TEXT_LABEL),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextBody),
                Node {
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
        });
}

/// One group of entries. It cannot shrink, or a short window would squeeze the
/// entries together before the list scrolled.
fn entry_group(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        MenuFitType::Group,
        Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// The entries in their groups. On desktop the first group is the
/// [`ContinueSlot`], so its lead entry follows whether a save is there to
/// continue.
fn spawn_menu_entries(
    list: &mut ChildSpawnerCommands,
    icons: &InterfaceIcons,
    #[cfg(not(target_arch = "wasm32"))] saves: &[WorldListing],
) {
    let entry = |label: &str, icon| tile_row(TileRowSpec::new(label, icons.menu(icon)));
    #[cfg(not(target_arch = "wasm32"))]
    list.spawn((entry_group("Menu Play Group"), ContinueSlot))
        .with_children(|group| spawn_play_entries(group, icons, saves, now_unix()));
    // The web build keeps no saved worlds, so New Game is the only entry here.
    #[cfg(target_arch = "wasm32")]
    list.spawn(entry_group("Menu Play Group"))
        .with_children(|group| {
            group.spawn(new_game_entry(true, icons));
        });
    list.spawn(entry_group("Menu Learn Group"))
        .with_children(|group| {
            group.spawn((
                Name::new("Lessons Button"),
                entry("Lessons", MenuIconType::Lessons),
                observe(on_training),
            ));
            group.spawn((
                Name::new("Scenarios Button"),
                entry("Scenarios", MenuIconType::Scenarios),
                observe(on_scenarios),
            ));
            group.spawn((
                Name::new("Sandbox Button"),
                entry("Sandbox", MenuIconType::Sandbox),
                observe(on_sandbox),
            ));
        });
    list.spawn(entry_group("Menu Setup Group"))
        .with_children(|group| {
            group.spawn((
                Name::new("Achievements Button"),
                entry("Achievements", MenuIconType::Achievements),
                observe(on_achievements),
            ));
            group.spawn((
                Name::new("Mods Button"),
                entry("Mods", MenuIconType::Mods),
                observe(on_mods),
            ));
            group.spawn((
                Name::new("Settings Button"),
                entry("Settings", MenuIconType::Settings),
                observe(on_settings),
            ));
        });
    // No process to quit on wasm; the browser tab owns the lifecycle.
    #[cfg(not(target_arch = "wasm32"))]
    list.spawn(entry_group("Menu Exit Group"))
        .with_children(|group| {
            group.spawn((
                Name::new("Exit Button"),
                tile_row(TileRowSpec::new("Exit", icons.menu(MenuIconType::Exit)).danger()),
                observe(on_exit),
            ));
        });
}

pub(crate) fn on_sandbox(
    _activate: On<Activate>,
    mut mode: ResMut<GameMode>,
    mut state: ResMut<NextState<GameStates>>,
) {
    *mode = GameMode::Sandbox;
    state.set(GameStates::Playing);
}

/// Quit the game. In a saved world (the pause menu's Exit) it waits on the
/// leave save first.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn on_exit(
    _activate: On<Activate>,
    mut commands: Commands,
    saved: Option<Res<WorldSaveSession>>,
    unsaved: Option<ResMut<UnsavedWork>>,
    mut exit: MessageWriter<AppExit>,
) {
    if unsaved.is_some_and(|mut work| work.stops(GuardedLeave::Exit)) {
        return;
    }
    if saved.is_some() {
        begin_leave(LeaveTarget::Exit, &mut commands);
        return;
    }
    exit.write(AppExit::Success);
}

/// Why the New Game hand-off could not resolve a scenario to load. Each is an
/// assembly fault in the base bundle or in the launch request, not a runtime
/// condition: the content lint refuses the declared-start faults offline, and
/// the picker, the handbook and `--scenario` only hand over registered ids.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NewGameStartFault {
    /// The base bundle declares no `new_game_scenario`.
    NoStartDeclared,
    /// The declared start is not in the registry.
    StartNotRegistered(ScenarioId),
    /// The declared start's world takes no session seed, so the seed New Game
    /// supplies would go unused (lint rule: the start must need the session).
    StartTakesNoSession {
        /// The declared start.
        id: ScenarioId,
        /// The world it declares instead.
        world: ScenarioWorldType,
    },
    /// The picked scenario is not in the registry.
    PickNotRegistered(ScenarioId),
    /// The resolved scenario takes its seed from the session and none exists:
    /// something other than New Game or Load reached the loader with it.
    NoSession(ScenarioId),
    /// The save Load brought in names a scenario the registry lacks. Load
    /// refuses such a save before it opens, so reaching this is a fault.
    ResumedNotRegistered(ScenarioId),
}

impl std::fmt::Display for NewGameStartFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoStartDeclared => {
                write!(f, "the base bundle declares no new_game_scenario")
            }
            Self::StartNotRegistered(id) => {
                write!(f, "the base-declared start '{id}' is not registered")
            }
            Self::StartTakesNoSession { id, world } => write!(
                f,
                "the base-declared start '{id}' declares world {world:?}; New Game supplies \
                 the seed, so the start must declare `world: Generated((seed: None))`"
            ),
            Self::PickNotRegistered(id) => {
                write!(f, "the picked scenario '{id}' is not registered")
            }
            Self::NoSession(id) => write!(
                f,
                "'{id}' declares `world: Generated((seed: None))` and no OpenWorldSession \
                 exists; only New Game's Create and Load may start it"
            ),
            Self::ResumedNotRegistered(id) => {
                write!(f, "the saved world's scenario '{id}' is not registered")
            }
        }
    }
}

/// The scenario the New Game hand-off loads: the scenario a Load's save
/// names (`resumed`) when one is waiting, else the [`NewGameScenario`] pick
/// when the picker, the handbook or `--scenario` set one, else the base
/// bundle's declared start ([`NewGameStart`], written by the bundle merge
/// from `base.bundle.nova`'s `new_game_scenario`).
///
/// A Load loads what it saved, not today's declared start: the saved state
/// belongs to that scenario. The declared start must take its seed from the
/// session, and whichever scenario resolves may need the session only when
/// `has_session`. There is no fallback past a fault: a start the base got
/// wrong is refused, not replaced by the first listed scenario.
pub(crate) fn resolve_new_game_scenario(
    scenarios: &GameScenarios,
    resumed: Option<&ScenarioId>,
    start: &NewGameStart,
    pick: &NewGameScenario,
    has_session: bool,
) -> Result<ScenarioConfig, NewGameStartFault> {
    let scenario = match (resumed, &pick.0, &start.0) {
        (Some(id), ..) => scenarios
            .get(id)
            .ok_or_else(|| NewGameStartFault::ResumedNotRegistered(id.clone()))?,
        (None, Some(id), _) => scenarios
            .get(id)
            .ok_or_else(|| NewGameStartFault::PickNotRegistered(id.clone()))?,
        (None, None, Some(id)) => {
            let scenario = scenarios
                .get(id)
                .ok_or_else(|| NewGameStartFault::StartNotRegistered(id.clone()))?;
            if !scenario.world.needs_session() {
                return Err(NewGameStartFault::StartTakesNoSession {
                    id: id.clone(),
                    world: scenario.world.clone(),
                });
            }
            scenario
        }
        (None, None, None) => return Err(NewGameStartFault::NoStartDeclared),
    };
    if scenario.world.needs_session() && !has_session {
        return Err(NewGameStartFault::NoSession(scenario.id.clone()));
    }
    Ok(scenario.clone())
}

/// In `NewGame` mode the menu itself provides the game: load the scenario
/// [`resolve_new_game_scenario`] names the moment gameplay starts. `Sandbox`
/// mode does nothing here - the editor owns that path.
///
/// A fault is logged and ends the app with an error exit, loading nothing:
/// the same refusal `--scenario` gives a session-seeded id at boot, reached
/// from the menu's Create, Load, the picker and the handbook.
pub(crate) fn start_new_game_scenario(
    mut commands: Commands,
    scenarios: Res<GameScenarios>,
    resumed: Option<Res<ResumedScenario>>,
    start: Res<NewGameStart>,
    pick: Res<NewGameScenario>,
    session: Option<Res<OpenWorldSession>>,
    mut exit: MessageWriter<AppExit>,
) {
    let resumed = resumed.as_ref().map(|resumed| &resumed.0.scenario_id);
    match resolve_new_game_scenario(&scenarios, resumed, &start, &pick, session.is_some()) {
        Ok(scenario) => commands.trigger(LoadScenario::strict(scenario)),
        Err(fault) => {
            error!("start_new_game_scenario: {fault}; New Game loads nothing");
            exit.write(AppExit::error());
        }
    }
}
