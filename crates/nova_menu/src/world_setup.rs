//! The New Game setup modal: the name a new open world is saved under, the
//! seed it is generated from, and the start role the player ship spawns as.
//!
//! New Game does not leave the menu. It opens this modal over it with a fresh
//! seed drawn from the game's entropy. The modal has two steps in one panel:
//! the world step (name and seed over the seed's chart preview, then Next)
//! and the role step (the start roles with their difficulty stars, the
//! selected role's details with its hull turning, its kit, its bonuses and
//! its objectives, then Create). Both
//! steps stay spawned and only one is shown, so Back keeps what was typed.
//! Only Create starts the world. On the desktop build the name field opens
//! on `New World`, and Create first makes the world's folder under
//! [`WorldsRoot`]; a name that is taken
//! or a folder that cannot be made is refused under the name field on the
//! world step and starts nothing. The world then saves itself as it is played,
//! and the Load screen brings it back. The web build saves nothing: the modal
//! says so, and the seed is the whole handle on a world.

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    input::mouse::MouseWheel,
    input_focus::{FocusCause, InputFocus},
    picking::hover::Hovered,
    prelude::*,
    tasks::{block_on, poll_once, AsyncComputeTaskPool, Task},
    ui::InteractionDisabled,
    ui_widgets::{observe, Activate, Button},
};
use bevy_rand::prelude::*;
use nova_assets::prelude::LoadedSectionPacks;
use nova_events::prelude::{SectorCoord, WorldExtentType};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{
    chart_cell_look, chart_cluster_color, chart_station_color, ChartSceneCell, ChartSceneMark,
    ChartSceneMarkType, ChartSceneView, CHART_YOU_COLOR,
};
use nova_interface::prelude::{icon_node, InterfaceIcons};
use nova_scenario::prelude::{
    resolve_ship_design, GameShipDesigns, GameStartRoles, OpenWorldSession, OwnedHullIdAllocator,
    RoleGoalType, ShipDesignId, ShipDesignSource, StartRole, StartRoleDesignId,
    StartRoleDifficultyType, StartingStation,
};
use nova_ship::prelude::{DesignSection, GameSections, GameStyles, ShipStyle};
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{UiSurfaceType, REPORT_Z},
    screen::{scroll_bar, scroll_column, scroll_row, scroll_viewport},
    theme,
    theme::UiColorType,
    widget::{
        action_row, button_stack, control_row, divider, group_stack, list_row,
        metrics::{GAP_S, GAP_XL, PAD_X, PANEL_PAD_MENU},
        panel, panel_head, text_field, ButtonCueType, ButtonSpec, ButtonVariant, PanelHeadTag,
        PanelHeadTitle, PanelHeadType, Selected, TextFieldError, TextFieldSpec, TextFieldValue,
        ThemedBorder, ThemedFill, ThemedRadius, ThemedSurface, ThemedText, Tooltip, UiText,
    },
};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::{create_world, world_slug, WorldSaveSession};
use nova_world_base::prelude::{
    start_preview, start_session, NovaLayeredWorld, StartPreview, START_PREVIEW_REACH,
};
use rand::Rng as _;

use crate::{
    preview::{
        preview_node, ExpandedHullPreview, HullCalloutType, MenuChartPreview, MenuHullPreview,
        HULL_PIN_PX,
    },
    scenarios::NewGameScenario,
    widgets::{
        back_button, button, button_slot, button_variant, detail_label, detail_line, detail_row,
        MAIN_SLOT_W, SIDE_SLOT_W,
    },
};

/// The modal's width as a share of the window, up to [`WORLD_SETUP_MAX_W`].
/// Both steps share it, so Next does not resize the modal under the pointer
/// and a long role text wraps instead of widening it.
const WORLD_SETUP_WIDTH_PCT: f32 = 92.0;

/// The modal's widest size in px: the role list and the role details side by
/// side.
const WORLD_SETUP_MAX_W: f32 = 640.0;

/// What the modal head's tag reads on the world step.
const WORLD_STEP_TAG: &str = "1/2 WORLD";

/// What the modal head's tag reads on the role step.
const ROLE_STEP_TAG: &str = "2/2 ROLE";

/// The role list's width on the role step.
const ROLE_LIST_W: f32 = 240.0;

/// The edge of a role icon on a role row and a Load row, in px.
pub(crate) const ROLE_ICON_PX: f32 = 18.0;

/// The width of the role list's Difficulty column: its head word at 13 px
/// with room either side, so the stars line up under it on every row.
const ROLE_DIFFICULTY_W: f32 = 72.0;

/// The edge of one difficulty star, in px.
const ROLE_STAR_PX: f32 = 13.0;

/// The gap between two difficulty stars, in px.
const ROLE_STAR_GAP: f32 = 1.0;

/// The widest seed: `u32::MAX` is ten digits.
const SEED_DIGITS: usize = 10;

/// The longest name the field takes: where `world_slug` refuses a name.
#[cfg(not(target_arch = "wasm32"))]
const NAME_CHARS: usize = 32;

/// The name the name field opens on when no world has it yet; see
/// [`unique_world_name`] for the one it opens on otherwise.
#[cfg(not(target_arch = "wasm32"))]
const DEFAULT_WORLD_NAME: &str = "New World";

/// The Randomize slot beside the seed field.
const RANDOMIZE_SLOT_W: f32 = 130.0;

/// The height of the seed's chart preview on the world step, where the
/// window has room for it.
const SEED_PREVIEW_H: f32 = 200.0;

/// The lowest the seed preview shrinks to in a window too short for the
/// world step.
const PREVIEW_MIN_H: f32 = 80.0;

/// The space (px) kept between the modal and the top and bottom window edges.
const WORLD_SETUP_VIEW_MARGIN_PX: f32 = 8.0;

/// The height of the hull's view on the role step.
const HULL_PREVIEW_H: f32 = 150.0;

/// The height of the role step's body, the role list beside the details.
/// It is fixed, so no role's text resizes the modal or moves Create; the
/// details scroll past it, and a short window shrinks it.
const ROLE_BODY_H: f32 = 540.0;

/// The folder saved worlds live in, or `None` when this system names none:
/// Create and Load then refuse visibly and start nothing.
///
/// `NovaMenuPlugin` inserts it from [`nova_assets::storage::worlds_root`]
/// unless the app already has one, so a test points it at a scratch folder
/// and never at the player's own worlds.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Clone, Debug)]
pub(crate) struct WorldsRoot(pub(crate) Option<std::path::PathBuf>);

/// Marker for the modal root.
#[derive(Component)]
pub(crate) struct WorldSetupOverlay;

/// Marker for the world name field. Desktop only: the web build saves no
/// world.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Component)]
pub(crate) struct WorldNameField;

/// Marker for the seed field.
#[derive(Component)]
pub(crate) struct WorldSeedField;

/// Marker for the seed's chart preview on the world step.
#[derive(Component)]
pub(crate) struct SeedPreview;

#[derive(Component)]
pub(crate) struct SeedChartLegend;

#[derive(Component)]
pub(crate) struct WorldSetupPanel;

#[derive(Component)]
struct ExpandRoleHull(String);

/// The expanded view owns input until it closes. The setup panel stays mounted.
#[derive(Component)]
pub(crate) struct RoleHullOverlay {
    opener: Entity,
}

/// The start of the seed the preview last drew, on the seed field.
///
/// Written by [`refresh_seed_preview`] when a draw lands, from the same
/// generator run as the chart; read by [`read_world_setup`], which marks the
/// field invalid for a seed with no start and greys Next until the typed
/// seed has one, and by [`on_create_world`], whose session takes the start.
/// A value for an older seed than the one typed is stale: it refuses
/// nothing and starts nothing.
/// Walks wait on it to know the chart drew the typed seed.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct SeedStart {
    /// The seed the preview drew.
    pub seed: u32,
    /// That seed's starting station, or `None` when it has none.
    pub start: Option<StartingStation>,
}

impl SeedStart {
    /// The start of `seed`, when this value is for `seed` and it has one.
    fn start_of(&self, seed: Option<u32>) -> Option<&StartingStation> {
        self.start.as_ref().filter(|_| Some(self.seed) == seed)
    }
}

/// The seed the preview is being drawn for, on the seed field, while a
/// worker describes it. [`refresh_seed_preview`] removes it when the draw
/// lands or the field no longer holds its seed; removing it drops the task.
#[derive(Component)]
pub(crate) struct SeedDraw {
    /// The seed being drawn.
    seed: u32,
    /// The draw: the seed's preview, or why the seed has none.
    task: Task<Result<StartPreview, String>>,
}

/// Marker for every New Game button: the menu's, whichever face it wears.
/// [`gate_new_game`] keeps it dead while no start role is loaded.
#[derive(Component)]
pub(crate) struct NewGameButton;

/// Marker for the head of the modal, whose tag names the step shown.
#[derive(Component)]
pub(crate) struct WorldSetupHead;

/// Marker for the world step: the name, the seed and Next.
#[derive(Component)]
pub(crate) struct WorldStep;

/// Marker for the role step: the start roles, their details and Create.
#[derive(Component)]
pub(crate) struct RoleStep;

/// Which step of the modal is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldSetupStepType {
    /// The world name and seed.
    World,
    /// The start role.
    Role,
}

/// Marker for the Next button, greyed while the name or the seed is refused.
#[derive(Component)]
pub(crate) struct WorldNextButton;

/// The start role the role step has selected, on the modal root. `None` only
/// when the loaded content has no start role: Create is then greyed.
#[derive(Component, Debug)]
pub(crate) struct SelectedStartRole(pub(crate) Option<StartRoleDesignId>);

/// One start role's button in the role list.
#[derive(Component)]
pub(crate) struct StartRoleButton(pub(crate) StartRoleDesignId);

/// The selected role's details pane; [`refresh_start_role_details`] rebuilds
/// its children.
#[derive(Component)]
pub(crate) struct StartRoleDetails;

/// The seed `text` spells: decimal digits only, inside `u32`. Blank, signed,
/// and overflowing text is not a seed.
pub(crate) fn parse_world_seed(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// A small label line in the modal.
fn label(name: &'static str, text: &str) -> impl Bundle {
    (
        Name::new(name),
        UiText,
        Text::new(text.to_string()),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextMuted),
    )
}

/// The main menu's New Game button. It is the lit call-to-action only while
/// `lit`: with a save to continue, Continue takes that place.
pub(crate) fn new_game_button(lit: bool) -> impl Bundle {
    let variant = if lit {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Default
    };
    (
        Name::new("New Game Button"),
        NewGameButton,
        button_variant("New Game", variant, None),
        observe(on_new_game),
    )
}

/// Keep every New Game button dead while no start role is loaded: a broken
/// mod set leaves nothing to start as, and the role step would open on an
/// empty list. Runs every menu frame over one or two buttons, so a button a
/// reconciler just respawned is gated on the frame it appears.
pub(crate) fn gate_new_game(
    mut commands: Commands,
    roles: Res<GameStartRoles>,
    buttons: Query<(Entity, Has<InteractionDisabled>), With<NewGameButton>>,
) {
    let dead = roles.0.is_empty();
    for (button, disabled) in &buttons {
        if dead && !disabled {
            commands.entity(button).insert(InteractionDisabled);
        } else if !dead && disabled {
            commands.entity(button).remove::<InteractionDisabled>();
        }
    }
}

/// Open the modal on the world step with a fresh seed and the first start
/// role selected.
pub(crate) fn on_new_game(
    _activate: On<Activate>,
    mut commands: Commands,
    mut rng: Single<&mut WyRand, With<GlobalRng>>,
    roles: Res<GameStartRoles>,
    icons: Res<InterfaceIcons>,
    #[cfg(not(target_arch = "wasm32"))] root: Res<WorldsRoot>,
) {
    let seed = rng.next_u32().to_string();
    #[cfg(not(target_arch = "wasm32"))]
    let name = unique_world_name(DEFAULT_WORLD_NAME, |slug| {
        root.0
            .as_deref()
            .is_some_and(|root| root.join(slug).exists())
    });
    #[cfg(target_arch = "wasm32")]
    let name = String::new();
    let first_role = roles.first().map(|role| role.id.clone());
    commands
        .spawn((
            WorldSetupOverlay,
            SelectedStartRole(first_role.clone()),
            DespawnOnExit(GameStates::MainMenu),
            Name::new("New Game Overlay"),
            // A modal blocker: the menu behind it takes no click while the
            // player is choosing a world.
            Pickable {
                should_block_lower: true,
                is_hoverable: false,
            },
            // ABSOLUTE for the same reason as the safe-mode report: the menu's
            // hidden screens still take layout space, and a modal in the flow
            // lays out below the viewport.
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                // The panel's height cap resolves against the space inside
                // this padding, so a short window keeps a margin round it.
                padding: UiRect::vertical(px(WORLD_SETUP_VIEW_MARGIN_PX)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("New Game Panel"),
                    WorldSetupPanel,
                    Visibility::Inherited,
                    Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        width: percent(WORLD_SETUP_WIDTH_PCT),
                        max_width: px(WORLD_SETUP_MAX_W),
                        // A short window (720 px at 150%) is lower than the
                        // steps: the seed preview gives up height and the
                        // role body shrinks, so the head and the button row
                        // stay in view.
                        max_height: percent(100),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::control(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent.spawn((
                        Name::new("New Game Title"),
                        WorldSetupHead,
                        panel_head("New Game", PanelHeadType::Inset, &[WORLD_STEP_TAG]),
                    ));
                    parent
                        .spawn((Name::new("World Step"), WorldStep, step_node(Display::Flex)))
                        .with_children(spawn_world_step(seed, name));
                    parent
                        .spawn((Name::new("Role Step"), RoleStep, step_node(Display::None)))
                        .with_children(spawn_role_step(&roles, &icons, first_role.as_ref()));
                });
        });
}

/// One step's column, shown or hidden by `display`: its fields over its
/// button row, a group gap apart.
fn step_node(display: Display) -> Node {
    Node {
        display,
        align_items: AlignItems::Stretch,
        // Lets the step go under its content height, so its preview shrinks
        // inside a height-capped panel.
        min_height: px(0),
        ..group_stack()
    }
}

/// A column of a step's field groups, a group gap apart. It goes under its
/// content height with the step.
fn field_groups(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            align_items: AlignItems::Stretch,
            min_height: px(0),
            ..group_stack()
        },
    )
}

/// One field group: a label and the control under it, [`GAP_S`] apart.
fn field_group(name: &'static str) -> impl Bundle {
    (
        Name::new(name),
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            row_gap: px(GAP_S),
            min_height: px(0),
            ..default()
        },
    )
}

/// The first free name in the series `base`, `base 2`, `base 3`, ...: the
/// first whose slug `taken` does not hold. A name that is no world name at
/// all ends the series as it is, and Create refuses it under the field.
///
/// A number, not `(1)`: a world name takes letters, digits, space, `_` and
/// `-` only, so a bracket would be refused by [`world_slug`].
#[cfg(not(target_arch = "wasm32"))]
fn unique_world_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut candidate = base.to_string();
    let mut n = 2u32;
    while world_slug(&candidate).is_ok_and(|slug| taken(&slug)) {
        candidate = format!("{base} {n}");
        n += 1;
    }
    candidate
}

/// The world step: the name (desktop) or the web note, the seed with
/// Randomize beside it, the seed's chart, then Cancel and Next.
fn spawn_world_step(seed: String, name: String) -> impl FnOnce(&mut ChildSpawnerCommands) {
    #[cfg(target_arch = "wasm32")]
    let _ = name;
    move |parent| {
        parent
            .spawn(field_groups("World Step Fields"))
            .with_children(|fields| {
                #[cfg(not(target_arch = "wasm32"))]
                fields
                    .spawn(field_group("World Name Group"))
                    .with_children(|group| {
                        group.spawn(label("World Name Label", "World name"));
                        group.spawn((
                            Name::new("World Name Field"),
                            WorldNameField,
                            text_field(
                                TextFieldSpec::new(name)
                                    .max_chars(NAME_CHARS)
                                    .outline_only(),
                            ),
                        ));
                    });
                fields
                    .spawn(field_group("World Seed Group"))
                    .with_children(|group| {
                        group.spawn(label("World Seed Label", "World seed"));
                        group
                            .spawn((
                                Name::new("World Seed Row"),
                                control_row(JustifyContent::FlexStart),
                            ))
                            .with_children(|row| {
                                row.spawn((
                                    Name::new("World Seed Field Slot"),
                                    Node {
                                        flex_grow: 1.0,
                                        min_width: px(0),
                                        ..default()
                                    },
                                ))
                                .with_child((
                                    Name::new("World Seed Field"),
                                    WorldSeedField,
                                    text_field(
                                        TextFieldSpec::new(seed)
                                            .max_chars(SEED_DIGITS)
                                            .digits()
                                            .outline_only(),
                                    ),
                                ));
                                row.spawn(button_slot(
                                    "Randomize Seed Button Slot",
                                    RANDOMIZE_SLOT_W,
                                ))
                                .with_child((
                                    Name::new("Randomize Seed Button"),
                                    button("Randomize"),
                                    observe(on_randomize_seed),
                                ));
                            });
                    });
                fields
                    .spawn((
                        Name::new("Seed Chart Frame"),
                        Node {
                            height: px(SEED_PREVIEW_H),
                            min_height: px(PREVIEW_MIN_H),
                            flex_direction: FlexDirection::Column,
                            border: UiRect::all(px(theme::BORDER_W)),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                        ThemedBorder::new(UiColorType::TextMuted),
                        ThemedRadius::control(),
                    ))
                    .with_children(|frame| {
                        frame.spawn((
                            SeedPreview,
                            preview_node(
                                "Seed Preview",
                                Node {
                                    flex_basis: px(0),
                                    flex_grow: 1.0,
                                    min_height: px(0),
                                    ..default()
                                },
                            ),
                        ));
                        frame.spawn((
                            SeedChartLegend,
                            Name::new("Seed Chart Legend"),
                            Node {
                                flex_wrap: FlexWrap::Wrap,
                                flex_shrink: 0.0,
                                column_gap: px(10.0),
                                row_gap: px(2.0),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            ThemedFill::new(UiColorType::Surface),
                            Pickable::IGNORE,
                        ));
                    });
            });
        parent
            .spawn((
                Name::new("World Step Actions"),
                action_row(JustifyContent::FlexEnd),
            ))
            .with_children(|actions| {
                actions
                    .spawn(button_slot("Cancel New Game Button Slot", SIDE_SLOT_W))
                    .with_child((
                        Name::new("Cancel New Game Button"),
                        back_button("Cancel"),
                        observe(on_cancel_new_game),
                    ));
                actions
                    .spawn(button_slot("World Next Button Slot", MAIN_SLOT_W))
                    .with_child((
                        Name::new("World Next Button"),
                        WorldNextButton,
                        button_variant("Next", ButtonVariant::Primary, None),
                        observe(on_world_next),
                    ));
            });
    }
}

/// What a screen reader reads for a role's difficulty cell, as the cell's
/// stars show it.
pub(crate) fn difficulty_label(difficulty: StartRoleDifficultyType) -> String {
    let stars = difficulty.stars();
    let noun = if stars == 1 { "star" } else { "stars" };
    format!(
        "Difficulty: {stars} {noun} out of {}",
        StartRoleDifficultyType::MAX_STARS
    )
}

/// A role row's difficulty cell: `difficulty`'s filled stars, then the
/// outlined slots up to [`StartRoleDifficultyType::MAX_STARS`], centred in
/// the fixed column.
fn spawn_difficulty_cell(
    row: &mut ChildSpawnerCommands,
    difficulty: StartRoleDifficultyType,
    star: &Handle<Image>,
    slot: &Handle<Image>,
) {
    row.spawn((
        Name::new("Start Role Difficulty"),
        AccessibleLabel::new(difficulty_label(difficulty)),
        Node {
            width: px(ROLE_DIFFICULTY_W),
            flex_shrink: 0.0,
            justify_content: JustifyContent::Center,
            column_gap: px(ROLE_STAR_GAP),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|cell| {
        for filled in (0..StartRoleDifficultyType::MAX_STARS).map(|k| k < difficulty.stars()) {
            let (name, mask) = if filled {
                ("Start Role Difficulty Star", star)
            } else {
                ("Start Role Difficulty Slot", slot)
            };
            cell.spawn((
                Name::new(name),
                icon_node(mask.clone(), UiColorType::TextBody, ROLE_STAR_PX),
            ));
        }
    });
}

/// The role step: one row per role, its icon before its name and its
/// difficulty stars in a fixed column, beside the selected role's details,
/// then Back, Cancel and Create in fixed slots. Create is greyed when there
/// is no role.
fn spawn_role_step(
    roles: &GameStartRoles,
    icons: &InterfaceIcons,
    selected: Option<&StartRoleDesignId>,
) -> impl FnOnce(&mut ChildSpawnerCommands) {
    let rows: Vec<(
        StartRoleDesignId,
        String,
        Handle<Image>,
        StartRoleDifficultyType,
    )> = roles
        .iter()
        .map(|role| {
            (
                role.id.clone(),
                role.name.clone(),
                icons.role(role.icon),
                role.difficulty,
            )
        })
        .collect();
    let (star, slot) = (icons.rating_star(), icons.rating_slot());
    let selected = selected.cloned();
    move |parent| {
        parent
            .spawn((
                Name::new("Start Role Body"),
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(GAP_XL),
                    height: px(ROLE_BODY_H),
                    // Goes under its height in a short window; the details
                    // scroll, so the button row stays in view.
                    min_height: px(0),
                    ..default()
                },
            ))
            .with_children(|body| {
                body.spawn((
                    Name::new("Start Role List"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: px(ROLE_LIST_W),
                        flex_shrink: 0.0,
                        row_gap: px(GAP_S),
                        ..default()
                    },
                ))
                .with_children(|list| {
                    // The head's right padding is a row's border and
                    // padding, so Difficulty centres over the star column.
                    list.spawn((
                        Name::new("Start Role Head"),
                        Node {
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::right(px(PAD_X + theme::BORDER_W)),
                            ..default()
                        },
                    ))
                    .with_children(|head| {
                        head.spawn(label("Start Role Label", "Start role"));
                        head.spawn((
                            label("Start Role Difficulty Label", "Difficulty"),
                            TextLayout::new(Justify::Center, LineBreak::NoWrap),
                            Node {
                                width: px(ROLE_DIFFICULTY_W),
                                ..default()
                            },
                        ));
                    });
                    for (id, name, icon, difficulty) in rows {
                        let mut row = list.spawn((
                            Name::new(format!("Start Role Button: {id}")),
                            StartRoleButton(id.clone()),
                            list_row(),
                            Button,
                            Hovered::default(),
                            observe(on_start_role_select),
                        ));
                        if selected.as_ref() == Some(&id) {
                            row.insert(Selected);
                        }
                        row.with_children(|row| {
                            row.spawn((
                                Name::new("Start Role Button Icon"),
                                icon_node(icon, UiColorType::Accent, ROLE_ICON_PX),
                            ));
                            row.spawn((
                                Name::new("Start Role Button Name"),
                                UiText,
                                Text::new(name),
                                TextFont {
                                    font_size: FontSize::Px(15.0),
                                    ..default()
                                },
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextBody),
                                Node {
                                    flex_grow: 1.0,
                                    min_width: px(0),
                                    ..default()
                                },
                            ));
                            spawn_difficulty_cell(row, difficulty, &star, &slot);
                        });
                    }
                });
                body.spawn((
                    Name::new("Start Role Details Row"),
                    Node {
                        flex_basis: px(0),
                        ..scroll_row()
                    },
                ))
                .with_children(|row| {
                    // Long role text wraps in the details instead of
                    // widening the modal, and scrolls instead of growing it.
                    row.spawn((
                        Name::new("Start Role Details"),
                        StartRoleDetails,
                        Node {
                            row_gap: button_stack().row_gap,
                            ..scroll_column()
                        },
                        scroll_viewport(),
                    ));
                    row.spawn((Name::new("Start Role Details Scroll Bar"), scroll_bar()));
                });
            });
        parent
            .spawn((
                Name::new("Role Step Actions"),
                action_row(JustifyContent::FlexEnd),
            ))
            .with_children(|actions| {
                actions
                    .spawn(button_slot("World Back Button Slot", SIDE_SLOT_W))
                    .with_child((
                        Name::new("World Back Button"),
                        back_button("Back"),
                        observe(on_world_back),
                    ));
                // Escape runs Back here, so only Back carries the key chip.
                actions
                    .spawn(button_slot("Cancel Role Step Button Slot", SIDE_SLOT_W))
                    .with_child((
                        Name::new("Cancel Role Step Button"),
                        button("Cancel"),
                        ButtonCueType::Back,
                        observe(on_cancel_new_game),
                    ));
                actions
                    .spawn(button_slot("Create World Button Slot", MAIN_SLOT_W))
                    .with_children(|slot| {
                        let mut create = slot.spawn((
                            Name::new("Create World Button"),
                            button_variant("Create", ButtonVariant::Primary, None),
                            ButtonCueType::Owned,
                            observe(on_create_world),
                        ));
                        if selected.is_none() {
                            create.insert(InteractionDisabled);
                        }
                    });
            });
    }
}

/// Show `step` and hide the other. Both steps stay spawned, so the fields
/// keep what was typed.
fn show_step(nodes: &mut StepNodes, step: WorldSetupStepType) {
    for (mut node, world, _) in nodes {
        let shown = match step {
            WorldSetupStepType::World => world,
            WorldSetupStepType::Role => !world,
        };
        node.display = if shown { Display::Flex } else { Display::None };
    }
}

/// The two step nodes, for [`show_step`].
pub(crate) type StepNodes<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, Has<WorldStep>, Has<RoleStep>),
    Or<(With<WorldStep>, With<RoleStep>)>,
>;

/// Write the step shown into the modal head's tag, so `1/2 WORLD` becomes
/// `2/2 ROLE` when Next lands and back when Back does.
pub(crate) fn sync_world_setup_tag(
    steps: Query<&Node, With<RoleStep>>,
    heads: Query<&Children, With<WorldSetupHead>>,
    tags: Query<&Children, With<PanelHeadTag>>,
    mut legends: Query<&mut Text, With<PanelHeadTitle>>,
) {
    let Some(role_step) = steps.iter().next() else {
        return;
    };
    let wanted = if role_step.display == Display::None {
        WORLD_STEP_TAG
    } else {
        ROLE_STEP_TAG
    };
    for head in &heads {
        for tag in head.iter().filter_map(|child| tags.get(child).ok()) {
            for legend in tag.iter() {
                if let Ok(mut text) = legends.get_mut(legend) {
                    if text.0 != wanted {
                        text.0 = wanted.to_string();
                    }
                }
            }
        }
    }
}

/// Go on to the role step when the typed seed and name are accepted and the
/// seed's start is drawn.
///
/// Next is greyed while either is refused or the start is being drawn; the
/// check here stops a press that lands before [`read_world_setup`] greys it.
pub(crate) fn on_world_next(
    _activate: On<Activate>,
    seed: Single<(&TextFieldValue, Option<&SeedStart>), With<WorldSeedField>>,
    #[cfg(not(target_arch = "wasm32"))] name: Single<
        &TextFieldValue,
        (With<WorldNameField>, Without<WorldSeedField>),
    >,
    mut nodes: StepNodes,
) {
    let (seed, start) = *seed;
    if start
        .and_then(|start| start.start_of(parse_world_seed(&seed.0)))
        .is_none()
    {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if world_slug(&name.0).is_err() {
        return;
    }
    show_step(&mut nodes, WorldSetupStepType::Role);
}

/// Go back to the world step, with the name and seed as they were typed.
pub(crate) fn on_world_back(_activate: On<Activate>, mut nodes: StepNodes) {
    show_step(&mut nodes, WorldSetupStepType::World);
}

/// Back out of setup once the expanded hull view has had first refusal.
/// Returns whether the modal was open to answer.
pub(crate) fn back_out_of_new_game(
    commands: &mut Commands,
    overlays: &Query<Entity, With<WorldSetupOverlay>>,
    nodes: &mut StepNodes,
) -> bool {
    if overlays.is_empty() {
        return false;
    }
    let on_role_step = nodes
        .iter()
        .any(|(node, _, role)| role && node.display != Display::None);
    if on_role_step {
        show_step(nodes, WorldSetupStepType::World);
    } else {
        close_new_game(commands, overlays);
    }
    true
}

fn on_expand_role_hull(
    activate: On<Activate>,
    mut commands: Commands,
    setup: Single<Entity, With<WorldSetupOverlay>>,
    mut panel_visibility: Single<&mut Visibility, With<WorldSetupPanel>>,
    role_step: Single<&Node, With<RoleStep>>,
    openers: Query<(&ExpandRoleHull, &ChildOf)>,
    parents: Query<&ChildOf>,
    hulls: Query<&MenuHullPreview>,
    focus: Option<ResMut<InputFocus>>,
) {
    if **panel_visibility == Visibility::Hidden || role_step.display == Display::None {
        return;
    }
    let Ok((title, slot)) = openers.get(activate.entity) else {
        return;
    };
    let Ok(hull) = parents
        .get(slot.parent())
        .and_then(|parent| hulls.get(parent.parent()))
    else {
        return;
    };
    **panel_visibility = Visibility::Hidden;
    let mut close = None;
    commands
        .spawn((
            Name::new("Expanded Role Hull"),
            RoleHullOverlay {
                opener: activate.entity,
            },
            ChildOf(*setup),
            Node {
                // The hidden setup panel keeps its layout and scroll position.
                position_type: PositionType::Absolute,
                flex_direction: FlexDirection::Column,
                width: percent(WORLD_SETUP_WIDTH_PCT),
                max_width: px(900.0),
                max_height: percent(96),
                padding: UiRect::all(px(PANEL_PAD_MENU)),
                row_gap: px(GAP_S),
                border: UiRect::all(px(theme::BORDER_W)),
                ..default()
            },
            ThemedRadius::control(),
            panel(),
        ))
        .with_children(|panel| {
            panel.spawn(panel_head(&title.0, PanelHeadType::Inset, &[]));
            panel.spawn((
                ExpandedHullPreview,
                hull.clone(),
                preview_node(
                    "Expanded Hull Turntable",
                    Node {
                        height: px(380.0),
                        min_height: px(0),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                ),
                ThemedBorder::new(UiColorType::TextMuted),
                ThemedRadius::control(),
            ));
            panel
                .spawn((
                    Name::new("Fitted Part Key"),
                    Node {
                        flex_wrap: FlexWrap::Wrap,
                        flex_shrink: 0.0,
                        column_gap: px(GAP_XL),
                        row_gap: px(GAP_S),
                        ..default()
                    },
                ))
                .with_children(|key| {
                    for kind in HullCalloutType::ALL {
                        let mut parts = hull
                            .sections
                            .iter()
                            .filter(|section| {
                                HullCalloutType::at(section).is_some_and(|(part, _)| part == kind)
                            })
                            .peekable();
                        if parts.peek().is_none() {
                            continue;
                        }
                        let text = match kind {
                            HullCalloutType::Weapon | HullCalloutType::Mining => {
                                let mut names = std::collections::BTreeMap::new();
                                for section in parts {
                                    *names.entry(section.config.base.name.as_str()).or_insert(0) +=
                                        1;
                                }
                                let names = names
                                    .into_iter()
                                    .map(|(name, count)| {
                                        if count == 1 {
                                            name.to_string()
                                        } else {
                                            format!("{name} x{count}")
                                        }
                                    })
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                let group = if kind == HullCalloutType::Weapon {
                                    "Weapons"
                                } else {
                                    "Equipment"
                                };
                                format!("{group}: {names}")
                            }
                            HullCalloutType::Thruster => format!("Thrusters: {}", parts.count()),
                            HullCalloutType::Intake => {
                                counted(parts.count() as u32, "cargo intake", "cargo intakes")
                            }
                            HullCalloutType::Dock => {
                                counted(parts.count() as u32, "docking port", "docking ports")
                            }
                        };
                        key.spawn(Node {
                            align_items: AlignItems::Center,
                            column_gap: px(GAP_S),
                            max_width: percent(100),
                            ..default()
                        })
                        .with_children(|entry| {
                            entry.spawn((
                                Node {
                                    width: px(HULL_PIN_PX),
                                    height: px(HULL_PIN_PX),
                                    flex_shrink: 0.0,
                                    align_items: AlignItems::Center,
                                    justify_content: JustifyContent::Center,
                                    border: UiRect::all(px(1.0)),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                kind.badge(),
                            ));
                            entry.spawn(label("Fitted Part Group", &text));
                        });
                    }
                });
            panel
                .spawn(action_row(JustifyContent::FlexEnd))
                .with_children(|row| {
                    row.spawn(button_slot("Close Hull View Slot", MAIN_SLOT_W))
                        .with_children(|slot| {
                            close = Some(
                                slot.spawn((
                                    Name::new("Close Hull View"),
                                    back_button("Close"),
                                    observe(on_close_role_hull),
                                ))
                                .id(),
                            );
                        });
                });
        });
    if let (Some(mut focus), Some(close)) = (focus, close) {
        focus.set(close, FocusCause::Navigated);
    }
}

/// The expanded preview has no wheel controls. The shared scroll driver
/// sends an unclaimed wheel to every viewport, including the hidden setup.
/// Drop it before either that driver or the Escape close runs.
pub(crate) fn isolate_role_hull_wheel(
    views: Query<(), With<RoleHullOverlay>>,
    mut wheel: ResMut<Messages<MouseWheel>>,
) {
    if !views.is_empty() {
        wheel.clear();
    }
}

fn on_close_role_hull(
    _activate: On<Activate>,
    mut commands: Commands,
    views: Query<(Entity, &RoleHullOverlay)>,
    mut panels: Query<&mut Visibility, With<WorldSetupPanel>>,
    mut focus: Option<ResMut<InputFocus>>,
) {
    close_role_hull(&mut commands, &views, &mut panels, focus.as_deref_mut());
}

pub(crate) fn close_role_hull(
    commands: &mut Commands,
    views: &Query<(Entity, &RoleHullOverlay)>,
    panels: &mut Query<&mut Visibility, With<WorldSetupPanel>>,
    focus: Option<&mut InputFocus>,
) -> bool {
    let Ok((view, overlay)) = views.single() else {
        return false;
    };
    commands.entity(view).despawn();
    if let Ok(mut panel) = panels.single_mut() {
        *panel = Visibility::Inherited;
    }
    if let Some(focus) = focus {
        focus.set(overlay.opener, FocusCause::Navigated);
    }
    true
}

/// Select the pressed role and move the row highlight to it.
pub(crate) fn on_start_role_select(
    activate: On<Activate>,
    mut commands: Commands,
    buttons: Query<&StartRoleButton>,
    highlighted: Query<Entity, (With<StartRoleButton>, With<Selected>)>,
    mut selection: Single<&mut SelectedStartRole>,
) {
    let Ok(button) = buttons.get(activate.entity) else {
        return;
    };
    if selection.0.as_ref() == Some(&button.0) {
        return;
    }
    for previous in &highlighted {
        commands.entity(previous).remove::<Selected>();
    }
    commands.entity(activate.entity).insert(Selected);
    selection.0 = Some(button.0.clone());
}

/// Select the role above on Up and the role below on Down, stopping at the
/// ends of the list, while the role step is shown. The step activates the
/// row as a click does, so the highlight, the details and the cue follow
/// the one select path.
///
/// It moves no `InputFocus`. The game installs no pointer focus, so a click
/// would leave focus on a keyed row. Enter or Space typed later into the
/// world step's fields would then activate that hidden row. Enter and Space
/// on the role step do nothing, and only Create starts the world.
pub(crate) fn step_start_role_with_keys(
    keys: Res<ButtonInput<KeyCode>>,
    roles: Res<GameStartRoles>,
    role_step: Query<&Node, With<RoleStep>>,
    panels: Query<&Visibility, With<WorldSetupPanel>>,
    selection: Query<&SelectedStartRole>,
    rows: Query<(Entity, &StartRoleButton)>,
    mut commands: Commands,
) {
    let up = keys.just_pressed(KeyCode::ArrowUp);
    if !(up || keys.just_pressed(KeyCode::ArrowDown)) {
        return;
    }
    // The expanded hull view hides the panel and answers its own keys.
    let shown = role_step.iter().any(|node| node.display != Display::None)
        && panels.iter().all(|panel| *panel != Visibility::Hidden);
    if !shown {
        return;
    }
    let roles = &roles.0;
    let Some(at) = selection
        .iter()
        .find_map(|selection| selection.0.as_ref())
        .and_then(|selected| roles.iter().position(|role| role.id == *selected))
    else {
        return;
    };
    let to = if up {
        at.saturating_sub(1)
    } else {
        (at + 1).min(roles.len() - 1)
    };
    if to == at {
        return;
    }
    if let Some((entity, _)) = rows.iter().find(|(_, row)| row.0 == roles[to].id) {
        commands.trigger(Activate { entity });
    }
}

/// A role's hull as its catalog names it.
///
/// The lint refuses a role whose hull is not in the catalog; the id stands
/// in only if a mod reload dropped the hull since.
fn hull_name(hull: &ShipDesignId, designs: &GameShipDesigns) -> String {
    designs
        .get_design(hull)
        .map_or_else(|| hull.to_string(), |design| design.name.clone())
}

/// A role's hull for the hull view: the sections it places, resolved
/// against the catalogs, and the skin and style it wears. `None` when the
/// catalog lacks the hull. A placed section whose prototype the catalog
/// lacks is skipped the way the spawn skips it.
fn role_hull_preview(
    hull: &ShipDesignId,
    designs: &GameShipDesigns,
    sections: &GameSections,
) -> Option<MenuHullPreview> {
    designs.get_design(hull)?;
    let source = ShipDesignSource::Prototype {
        id: hull.clone(),
        section_patches: Default::default(),
    };
    let (resolved, _) = resolve_ship_design(&source, designs, sections);
    Some(MenuHullPreview {
        sections: resolved
            .sections
            .into_iter()
            .map(|section| DesignSection {
                id: section.id,
                position: section.position,
                rotation: section.rotation,
                config: section.config,
            })
            .collect(),
        skin: resolved.presentation.skin,
        style: ShipStyle {
            style: resolved.presentation.style,
            palette: resolved.presentation.palette,
        },
    })
}

/// `n` of a thing: `1 ship`, `3 ships`.
fn counted(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// What one goal step asks of the player, as its predicate counts it in
/// `nova_world_base::goal`: hand-ins by the job kinds the board names, ships
/// neutralized, or stations owned at once.
fn objective(kind: &RoleGoalType) -> String {
    match *kind {
        RoleGoalType::OreDeliveries { jobs } => format!(
            "Hand in {}",
            counted(
                jobs,
                "raw-material Delivery job",
                "raw-material Delivery jobs"
            )
        ),
        RoleGoalType::Recoveries { jobs } => {
            format!("Hand in {}", counted(jobs, "Salvage job", "Salvage jobs"))
        }
        RoleGoalType::CargoRuns { jobs } => format!(
            "Hand in {}",
            counted(
                jobs,
                "Delivery/Supply/Escort job",
                "Delivery/Supply/Escort jobs"
            )
        ),
        RoleGoalType::KillList { hulls } => {
            format!(
                "Hand in bounties on {}",
                counted(hulls, "ship", "distinct ships")
            )
        }
        RoleGoalType::Patrols { jobs } => format!(
            "Hand in {}",
            counted(
                jobs,
                "Distress/Supply/Escort job",
                "Distress/Supply/Escort jobs"
            )
        ),
        RoleGoalType::Outlaw { hulls } => format!("Neutralize {}", counted(hulls, "ship", "ships")),
        RoleGoalType::StationsOwned { stations: 1 } => "Own a station".to_string(),
        RoleGoalType::StationsOwned { stations } => format!("Own {stations} stations"),
    }
}

/// Research nodes are unlocked; fitted perks do not grant any research.
/// Content lint rejects unknown IDs; a node removed during a reload cannot
/// supply a name or hover description.
fn role_bonuses(
    line: &mut ChildSpawnerCommands,
    role: &StartRole,
    research: &GameResearchTree,
    sections: &GameSections,
) {
    let grants = role.research_grants.iter().filter_map(|id| {
        let node = research.get(id)?;
        Some((
            format!("{} (Research)", node.display_name()),
            format!("Unlocked at the start. {}", node.description()),
        ))
    });
    let perks = role.fitted_section_perks.iter().filter_map(|id| {
        let section = sections.get_section(id)?;
        Some((
            format!("{} (Section)", section.base.name),
            format!(
                "{} Already fitted. You still need research to fit another.",
                section.base.description
            ),
        ))
    });
    let mut bonuses = grants.chain(perks).peekable();
    if bonuses.peek().is_none() {
        return;
    }
    line.spawn(detail_line("Start Role Details Bonuses"))
        .with_children(|row| {
            row.spawn(detail_label("Bonuses"));
            row.spawn(Node {
                flex_basis: px(0),
                flex_grow: 1.0,
                min_width: px(0),
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(GAP_S),
                row_gap: px(GAP_S),
                ..default()
            })
            .with_children(|chips| {
                for (label, prose) in bonuses {
                    chips
                        .spawn((
                            Node {
                                padding: UiRect::axes(px(GAP_S), px(2.0)),
                                max_width: percent(100),
                                border: UiRect::all(px(theme::BORDER_W)),
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            BorderColor::all(Color::NONE),
                            ThemedSurface(UiSurfaceType::RecipeNeed),
                            ThemedRadius::control(),
                            Tooltip(prose),
                        ))
                        .with_children(|chip| {
                            chip.spawn((
                                UiText,
                                Text::new(label),
                                TextFont {
                                    font_size: FontSize::Px(12.0),
                                    ..default()
                                },
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextBody),
                                Pickable::IGNORE,
                            ));
                        });
                }
            });
        });
}

/// Rebuild the details pane from the selected role: its name, how it plays,
/// its hull turning in its view, then its hull's name, its credits, its
/// cargo as item tiles, its bonuses ([`role_bonuses`]) when it has any, and
/// every goal step in order ([`objective`]).
#[expect(
    clippy::too_many_arguments,
    reason = "one Bevy system reads every catalog the details name"
)]
pub(crate) fn refresh_start_role_details(
    mut commands: Commands,
    selections: Query<&SelectedStartRole, Changed<SelectedStartRole>>,
    mut panes: Query<(Entity, &mut ScrollPosition), With<StartRoleDetails>>,
    roles: Res<GameStartRoles>,
    designs: Res<GameShipDesigns>,
    sections: Res<GameSections>,
    items: Res<GameItems>,
    research: Res<GameResearchTree>,
    icons: Res<InterfaceIcons>,
) {
    let Some(selection) = selections.iter().next() else {
        return;
    };
    let Ok((pane, mut scroll)) = panes.single_mut() else {
        return;
    };
    *scroll = ScrollPosition::default();
    commands.entity(pane).despawn_related::<Children>();
    // No role, no details: the empty list and the dead Create carry it.
    let Some(role) = selection.0.as_ref().and_then(|id| roles.get_role(id)) else {
        return;
    };
    let hull = role_hull_preview(&role.hull, &designs, &sections);
    // The lint refuses a kit item the catalog lacks; only a mod reload that
    // dropped it since leaves one with no name or icon to draw.
    let cargo: Vec<_> = role
        .kit
        .stock
        .stacks()
        .filter_map(|(item, count)| {
            let Some(design) = items.get(item) else {
                warn!("start role '{}' carries unknown item '{item}'", role.id);
                return None;
            };
            Some((design, count))
        })
        .collect();
    commands.entity(pane).with_children(|details| {
        details.spawn((
            Name::new("Start Role Details Name"),
            UiText,
            Text::new(role.name.clone()),
            TextFont {
                font_size: FontSize::Px(18.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Text),
        ));
        details.spawn((
            Name::new("Start Role Details About"),
            UiText,
            Text::new(role.about.clone()),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextBody),
        ));
        if let Some(hull) = hull {
            details
                .spawn((
                    hull,
                    preview_node(
                        "Start Role Hull Preview",
                        Node {
                            height: px(HULL_PREVIEW_H),
                            // The details scroll: the view keeps its height.
                            flex_shrink: 0.0,
                            border: UiRect::all(px(theme::BORDER_W)),
                            ..default()
                        },
                    ),
                    ThemedBorder::new(UiColorType::TextMuted),
                    ThemedRadius::control(),
                ))
                .with_children(|preview| {
                    preview
                        .spawn(Node {
                            position_type: PositionType::Absolute,
                            top: px(GAP_S),
                            right: px(GAP_S),
                            ..default()
                        })
                        .with_child((
                            Name::new("Expand Role Hull"),
                            ExpandRoleHull(hull_name(&role.hull, &designs)),
                            nova_ui::widget::button(ButtonSpec::control("Expand")),
                            observe(on_expand_role_hull),
                        ));
                });
        }
        details.spawn((Name::new("Start Role Details Separator"), divider()));
        details
            .spawn((
                Name::new("Start Role Details Rows"),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(GAP_S),
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .with_children(|lines| {
                lines.spawn(detail_row(
                    "Start Role Details Hull",
                    "Hull",
                    hull_name(&role.hull, &designs),
                    UiColorType::TextBody,
                ));
                lines.spawn(detail_row(
                    "Start Role Details Credits",
                    "Credits",
                    cr_text(role.kit.credits),
                    UiColorType::TextBody,
                ));
                if cargo.is_empty() {
                    lines.spawn(detail_row(
                        "Start Role Details Cargo",
                        "Cargo",
                        "Empty".to_string(),
                        UiColorType::TextBody,
                    ));
                } else {
                    lines
                        .spawn(detail_line("Start Role Details Cargo"))
                        .with_children(|line| {
                            line.spawn(detail_label("Cargo"));
                            line.spawn((
                                Name::new("Start Role Details Cargo Tiles"),
                                Node {
                                    flex_grow: 1.0,
                                    flex_basis: px(0),
                                    min_width: px(0),
                                    flex_wrap: FlexWrap::Wrap,
                                    column_gap: px(GAP_S),
                                    row_gap: px(GAP_S),
                                    ..default()
                                },
                            ))
                            .with_children(|tiles| {
                                for (item, count) in cargo {
                                    tiles
                                        .spawn((
                                            Node {
                                                align_items: AlignItems::Center,
                                                max_width: percent(100),
                                                column_gap: px(4),
                                                padding: UiRect::axes(px(4), px(2)),
                                                border: UiRect::all(px(theme::BORDER_W)),
                                                ..default()
                                            },
                                            BackgroundColor(Color::NONE),
                                            BorderColor::all(Color::NONE),
                                            ThemedSurface(UiSurfaceType::RecipeNeed),
                                        ))
                                        .with_children(|tile| {
                                            tile.spawn(icon_node(
                                                icons.item_categories.icon(item.category),
                                                item.category.tone(),
                                                14.0,
                                            ));
                                            tile.spawn((
                                                UiText,
                                                Text::new(format!("{} x{count}", item.name)),
                                                TextFont {
                                                    font_size: FontSize::Px(12.0),
                                                    ..default()
                                                },
                                                TextColor(Color::NONE),
                                                ThemedText::new(UiColorType::TextBody),
                                            ));
                                        });
                                }
                            });
                        });
                }
                role_bonuses(lines, role, &research, &sections);
                for (index, step) in role.goal.steps.iter().enumerate() {
                    lines.spawn(detail_row(
                        "Start Role Details Objective",
                        if index == 0 { "Objectives" } else { "" },
                        format!("{}. {}", index + 1, objective(&step.kind)),
                        UiColorType::TextBody,
                    ));
                }
            });
    });
}

/// Draw the typed seed's chart in the world step's preview: the cells round
/// the seed's starting station as the generator describes them, every
/// station in reach marked and the start where it stands in its cell. A
/// seed with no start draws an empty grid, and the seed field refuses it. Only the
/// start is labelled, YOU: the gallery mock also labels the starting station
/// STN-1, but a chart code is the station's place in the found order, and
/// sensors may find another station first, so no code is known before play.
///
/// The description takes seconds, so it runs on `AsyncComputeTaskPool` as a
/// [`SeedDraw`] on the seed field, and the menu keeps its frame. A typed seed
/// that is neither drawn nor being drawn starts one; a draw for a seed the
/// field no longer holds is dropped before it is read, so only the latest
/// seed's chart lands. A seed that is not a number is the field's refusal:
/// it drops the draw and leaves the last chart standing. The landed result
/// goes on the field as [`SeedStart`], with the start Create takes.
pub(crate) fn refresh_seed_preview(
    mut commands: Commands,
    mut seeds: Query<
        (
            Entity,
            &TextFieldValue,
            Option<&SeedStart>,
            Option<&mut SeedDraw>,
        ),
        With<WorldSeedField>,
    >,
    previews: Query<Entity, With<SeedPreview>>,
    legend: Query<Entity, With<SeedChartLegend>>,
    loaded: Res<LoadedSectionPacks>,
    styles: Res<GameStyles>,
    items: Res<GameItems>,
    consumables: Res<GameConsumables>,
    recipes: Res<GameRecipes>,
    research: Res<GameResearchTree>,
    profiles: Res<GameTradeProfiles>,
) {
    let (Some((seed_field, typed, drawn, drawing)), Ok(preview)) =
        (seeds.iter_mut().next(), previews.single())
    else {
        return;
    };
    let wanted = parse_world_seed(&typed.0);
    let mut drawing = match drawing {
        Some(drawing) if Some(drawing.seed) != wanted => {
            // Dropping the task drops its cell tasks not yet run.
            commands.entity(seed_field).remove::<SeedDraw>();
            None
        }
        drawing => drawing,
    };
    let Some(seed) = wanted else {
        return;
    };
    if let Some(drawing) = drawing.as_deref_mut() {
        let Some(described) = block_on(poll_once(&mut drawing.task)) else {
            return;
        };
        let (view, start) = seed_chart(seed, described);
        if let Ok(legend) = legend.single() {
            update_seed_chart_legend(&mut commands, legend, &view);
        }
        commands.entity(preview).insert(MenuChartPreview(view));
        commands
            .entity(seed_field)
            .remove::<SeedDraw>()
            .insert(SeedStart { seed, start });
        return;
    }
    if drawn.is_some_and(|drawn| drawn.seed == seed) {
        return;
    }
    let (loaded, styles, items, consumables, recipes, research, profiles) = (
        loaded.clone(),
        styles.clone(),
        items.clone(),
        consumables.clone(),
        recipes.clone(),
        research.clone(),
        profiles.clone(),
    );
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let generator = NovaLayeredWorld::from_loaded(
            &loaded,
            &styles,
            &items,
            &consumables,
            &recipes,
            &research,
            &profiles,
            WorldExtentType::Unbounded,
        )
        .map_err(|faults| {
            faults
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        })?;
        start_preview(seed, generator)
            .await
            .map_err(|fault| fault.to_string())
    });
    commands.entity(seed_field).insert(SeedDraw { seed, task });
}

/// Rebuild only the footer. Its swatches use the same tone pick as the cells
/// and marks in the finished draw, not every cluster the generator reports.
fn update_seed_chart_legend(commands: &mut Commands, legend: Entity, view: &ChartSceneView) {
    let mut entries = Vec::new();
    for cluster in ClusterType::ALL {
        if view
            .cells
            .iter()
            .any(|cell| cell.look == chart_cell_look(Some(&[cluster])))
        {
            entries.push((cluster.label(), chart_cluster_color(cluster), false));
        }
    }
    for (dead, text) in [(false, "station"), (true, "derelict station")] {
        if view.marks.iter().any(|mark| {
            matches!(mark.kind,
                ChartSceneMarkType::Station { dead: actual, .. } if actual == dead
            )
        }) {
            entries.push((text, chart_station_color(dead, false), false));
        }
    }
    if view.you.is_some() {
        entries.push(("you", CHART_YOU_COLOR, true));
    }
    commands
        .entity(legend)
        .despawn_related::<Children>()
        .with_children(|line| {
            for (text, tone, round) in entries {
                line.spawn((
                    Node {
                        align_items: AlignItems::Center,
                        column_gap: px(4.0),
                        margin: UiRect::left(px(4.0)),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|entry| {
                    entry.spawn((
                        Node {
                            width: px(8.0),
                            height: px(8.0),
                            border_radius: if round {
                                BorderRadius::MAX
                            } else {
                                BorderRadius::ZERO
                            },
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        ThemedFill::new(tone),
                        Pickable::IGNORE,
                    ));
                    entry.spawn((
                        UiText,
                        Text::new(text),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::TextMuted),
                        Pickable::IGNORE,
                    ));
                });
            }
        });
}

/// The chart a landed draw of `seed` shows, and the start it found: an empty
/// grid and no start for a seed the generator refused.
fn seed_chart(
    seed: u32,
    described: Result<StartPreview, String>,
) -> (ChartSceneView, Option<StartingStation>) {
    match described {
        Ok(described) => (
            ChartSceneView {
                centre: described.cell(),
                reach: START_PREVIEW_REACH,
                cells: described
                    .cells
                    .iter()
                    .map(|(at, clusters)| ChartSceneCell {
                        at: *at,
                        look: chart_cell_look(Some(clusters)),
                    })
                    .collect(),
                marks: described
                    .stations
                    .iter()
                    .map(|(at, dead)| ChartSceneMark {
                        at: *at,
                        kind: ChartSceneMarkType::Station {
                            dead: *dead,
                            owned: false,
                            refusing: false,
                        },
                        code: String::new(),
                    })
                    .collect(),
                selected: None,
                you: Some(described.start_within_cell() * nova_hud::prelude::CHART_CELL),
            },
            Some(described.start),
        ),
        Err(refusal) => {
            debug!("seed {seed} has no start: {refusal}");
            (
                ChartSceneView {
                    centre: SectorCoord::ORIGIN,
                    reach: START_PREVIEW_REACH,
                    cells: Vec::new(),
                    marks: Vec::new(),
                    selected: None,
                    you: None,
                },
                None,
            )
        }
    }
}

/// Refuse a typed name or seed inline, and grey Next while either stands or
/// the typed seed's start is still being drawn.
///
/// Reads the fields, not the press: a bad name or seed shows as refused while
/// it is typed, and Next cannot look like it works on it. A seed is refused
/// when it does not parse, and when [`SeedStart`] says the preview found no
/// start for it. A seed being drawn is not refused; only Next waits on it,
/// greyed, so the role step always opens on a seed with a start. A name is
/// checked for its form here; a taken name is refused by Create itself,
/// which is the one check that cannot go stale. The fields draw the refusal
/// as their invalid outline only.
pub(crate) fn read_world_setup(
    mut commands: Commands,
    #[cfg(not(target_arch = "wasm32"))] names: Query<
        (Entity, Ref<TextFieldValue>),
        (With<WorldNameField>, Without<WorldSeedField>),
    >,
    seeds: Query<(Entity, Ref<TextFieldValue>, Option<Ref<SeedStart>>), With<WorldSeedField>>,
    buttons: Query<Entity, With<WorldNextButton>>,
) {
    let Some((seed_field, seed, start)) = seeds.iter().next() else {
        return;
    };
    let parsed = parse_world_seed(&seed.0);
    let no_start = start
        .as_ref()
        .is_some_and(|start| Some(start.seed) == parsed && start.start.is_none());
    let drawn = start
        .as_ref()
        .is_some_and(|start| start.start_of(parsed).is_some());
    #[cfg_attr(
        target_arch = "wasm32",
        expect(unused_mut, reason = "only the native build adds the name check")
    )]
    let mut checks = vec![(
        seed_field,
        seed.is_changed() || start.as_ref().is_some_and(Ref::is_changed),
        if parsed.is_some() && !no_start {
            Ok(())
        } else {
            Err(String::new())
        },
    )];
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((name_field, name)) = names.iter().next() {
        checks.push((
            name_field,
            name.is_changed(),
            world_slug(&name.0)
                .map(|_| ())
                .map_err(|refusal| refusal.to_string()),
        ));
    }
    if !checks.iter().any(|(_, changed, _)| *changed) {
        return;
    }
    for (field, changed, check) in &checks {
        if !changed {
            continue;
        }
        match check {
            Ok(()) => {
                commands.entity(*field).remove::<TextFieldError>();
            }
            Err(refusal) => {
                commands
                    .entity(*field)
                    .insert(TextFieldError(refusal.clone()));
            }
        }
    }
    let valid = drawn && checks.iter().all(|(_, _, check)| check.is_ok());
    for button in &buttons {
        if valid {
            commands.entity(button).remove::<InteractionDisabled>();
        } else {
            commands.entity(button).insert(InteractionDisabled);
        }
    }
}

/// Write a fresh seed into the field.
pub(crate) fn on_randomize_seed(
    _activate: On<Activate>,
    mut rng: Single<&mut WyRand, With<GlobalRng>>,
    mut fields: Query<&mut TextFieldValue, With<WorldSeedField>>,
) {
    for mut value in &mut fields {
        value.0 = rng.next_u32().to_string();
    }
}

/// Why New Game starts nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewWorldRefusalType {
    /// The main menu is not shown: a world starts from the menu only.
    NotOnMenu,
    /// No loaded start role has the id; the ids the content holds.
    UnknownRole {
        /// Every loaded start role's id.
        roles: Vec<String>,
    },
    /// The seed has no start, or the loaded content builds no world: why.
    NoStart(String),
    /// This system names no worlds folder, so no world can be saved.
    NoWorldsFolder,
    /// The world's folder could not be made: a taken or invalid name, or a
    /// file error.
    Folder(String),
}

/// What a started New Game is: the world's name, its seed and the start
/// role's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewWorldDone {
    /// The world's name; empty on the web build, which saves no world.
    pub name: String,
    /// The seed.
    pub seed: u32,
    /// The start role's name, as the role list shows it.
    pub role: String,
}

/// What Create writes to start a world: the world's folder and its save
/// session on the desktop, the open world session, a fresh hull id
/// allocator, the game mode and the state, and the modal's close. The owner
/// of New Game's start: [`on_create_world`] runs it with the modal's fields
/// and [`run_new_world`] with a command's.
#[derive(SystemParam)]
pub(crate) struct NewWorldStart<'w, 's> {
    commands: Commands<'w, 's>,
    #[cfg(not(target_arch = "wasm32"))]
    root: Res<'w, WorldsRoot>,
    overlays: Query<'w, 's, Entity, With<WorldSetupOverlay>>,
    mode: ResMut<'w, GameMode>,
    state: ResMut<'w, NextState<GameStates>>,
    pick: ResMut<'w, NewGameScenario>,
}

impl NewWorldStart<'_, '_> {
    /// Start the open world named `name` on `seed` as `role` at `start`.
    ///
    /// On the desktop build the world's folder is made first, under `name`;
    /// a refused folder starts nothing. The new folder's session then saves
    /// the world from its first frame. Clears the Scenarios picker's
    /// override, so `start_new_game_scenario` loads the base bundle's
    /// declared start, and closes the modal, so a second press in the same
    /// frame has nothing to land on.
    fn begin(
        &mut self,
        name: &str,
        seed: u32,
        role: StartRoleDesignId,
        start: StartingStation,
    ) -> Result<(), NewWorldRefusalType> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(root) = &self.root.0 else {
                return Err(NewWorldRefusalType::NoWorldsFolder);
            };
            let (folder, lock) = create_world(root, name)
                .map_err(|refusal| NewWorldRefusalType::Folder(refusal.to_string()))?;
            self.commands.insert_resource(WorldSaveSession::created(
                folder,
                lock,
                name.trim().to_string(),
                seed,
                role.clone(),
            ));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = name;
        self.commands
            .insert_resource(OpenWorldSession { seed, role, start });
        // A new world mints from zero; `SpawnStartRole` mints the start ship's id.
        self.commands
            .insert_resource(OwnedHullIdAllocator::default());
        self.pick.0 = None;
        *self.mode = GameMode::NewGame;
        self.state.set(GameStates::Playing);
        for overlay in &self.overlays {
            self.commands.entity(overlay).despawn();
        }
        Ok(())
    }
}

/// Start the open world on the typed seed as the selected start role.
///
/// The seed's starting station is the one its preview drew ([`SeedStart`]):
/// Next opens the role step only once it is drawn, so Create runs no
/// generator and the menu keeps its frame. A press without a drawn start for
/// the typed seed is denied and starts nothing.
///
/// The start is [`NewWorldStart`]'s. A refused folder on the desktop build
/// shows under the name field, the modal goes back to the world step, and
/// nothing starts.
pub(crate) fn on_create_world(
    _activate: On<Activate>,
    field: Single<(&TextFieldValue, Option<&SeedStart>), With<WorldSeedField>>,
    #[cfg(not(target_arch = "wasm32"))] name_field: Single<
        (Entity, &TextFieldValue),
        (With<WorldNameField>, Without<WorldSeedField>),
    >,
    #[cfg(not(target_arch = "wasm32"))] mut nodes: StepNodes,
    selection: Single<&SelectedStartRole>,
    mut begin: NewWorldStart,
    bank: Option<Res<SoundBank<UiSfx>>>,
) {
    let (seed_field, drawn) = *field;
    let Some(seed) = parse_world_seed(&seed_field.0) else {
        play_menu_deny(&mut begin.commands, bank.as_deref());
        return;
    };
    let Some(start) = drawn.and_then(|drawn| drawn.start_of(Some(seed))).cloned() else {
        play_menu_deny(&mut begin.commands, bank.as_deref());
        return;
    };
    let Some(role) = selection.0.clone() else {
        play_menu_deny(&mut begin.commands, bank.as_deref());
        return;
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (name_entity, name) = (name_field.0, name_field.1 .0.clone());
    #[cfg(target_arch = "wasm32")]
    let name = String::new();
    match begin.begin(&name, seed, role, start) {
        Ok(()) => play_menu_select(&mut begin.commands, bank.as_deref()),
        Err(refusal) => {
            #[cfg(not(target_arch = "wasm32"))]
            {
                // No worlds folder reads as an empty error: the field turns
                // red with nothing to fix in the name.
                let text = match refusal {
                    NewWorldRefusalType::Folder(text) => text,
                    _ => String::new(),
                };
                begin
                    .commands
                    .entity(name_entity)
                    .insert(TextFieldError(text));
                show_step(&mut nodes, WorldSetupStepType::World);
            }
            #[cfg(target_arch = "wasm32")]
            let _ = refusal;
            play_menu_deny(&mut begin.commands, bank.as_deref());
        }
    }
}

/// Start a New Game on `seed` as the start role `role` (its id, any case),
/// named `name` or, with none, the name the modal would open on: the
/// session of [`start_session`], the same start the preview draws, and the
/// start of [`NewWorldStart`], the one Create runs. Main menu only. The
/// world enters `Playing` on the next state transition.
///
/// # Errors
///
/// [`NewWorldRefusalType`]: off the menu, an unknown role, a seed with no
/// start, or a world folder that cannot be made. A refusal starts nothing
/// and makes no folder.
pub fn run_new_world(
    world: &mut World,
    seed: u32,
    role: &str,
    name: Option<&str>,
) -> Result<NewWorldDone, NewWorldRefusalType> {
    if world.get_resource::<State<GameStates>>().map(State::get) != Some(&GameStates::MainMenu) {
        return Err(NewWorldRefusalType::NotOnMenu);
    }
    let roles = world.resource::<GameStartRoles>();
    let Some(picked) = roles
        .iter()
        .find(|known| known.id.to_string().eq_ignore_ascii_case(role.trim()))
    else {
        return Err(NewWorldRefusalType::UnknownRole {
            roles: roles.iter().map(|known| known.id.to_string()).collect(),
        });
    };
    let (role_id, role_name) = (picked.id.clone(), picked.name.clone());
    #[cfg(not(target_arch = "wasm32"))]
    let name = match name {
        Some(name) => name.trim().to_string(),
        None => {
            let root = world.resource::<WorldsRoot>().0.clone();
            unique_world_name(DEFAULT_WORLD_NAME, |slug| {
                root.as_deref().is_some_and(|root| root.join(slug).exists())
            })
        }
    };
    #[cfg(target_arch = "wasm32")]
    let name = {
        let _ = name;
        String::new()
    };
    let session = world
        .run_system_once_with(
            |In((seed, role)): In<(u32, StartRoleDesignId)>,
             loaded: Res<LoadedSectionPacks>,
             styles: Res<GameStyles>,
             items: Res<GameItems>,
             consumables: Res<GameConsumables>,
             recipes: Res<GameRecipes>,
             research: Res<GameResearchTree>,
             profiles: Res<GameTradeProfiles>| {
                start_session(
                    seed,
                    role,
                    &loaded,
                    &styles,
                    &items,
                    &consumables,
                    &recipes,
                    &research,
                    &profiles,
                )
            },
            (seed, role_id),
        )
        .map_err(|_| NewWorldRefusalType::NoStart("the content is not loaded".to_string()))?
        .map_err(NewWorldRefusalType::NoStart)?;
    world
        .run_system_once_with(
            |In((name, session)): In<(String, OpenWorldSession)>, mut begin: NewWorldStart| {
                begin.begin(&name, session.seed, session.role, session.start)
            },
            (name.clone(), session),
        )
        .map_err(|_| NewWorldRefusalType::NotOnMenu)??;
    Ok(NewWorldDone {
        name,
        seed,
        role: role_name,
    })
}

/// Close the modal and nothing else.
pub(crate) fn on_cancel_new_game(
    _activate: On<Activate>,
    mut commands: Commands,
    overlays: Query<Entity, With<WorldSetupOverlay>>,
) {
    close_new_game(&mut commands, &overlays);
}

/// Despawn the modal: the body of every Cancel, which Escape runs from the
/// world step.
fn close_new_game(commands: &mut Commands, overlays: &Query<Entity, With<WorldSetupOverlay>>) {
    for overlay in overlays {
        commands.entity(overlay).despawn();
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::unique_world_name;

    /// The default name counts up past the worlds that exist: a fresh root
    /// opens on the base name, a root holding it opens on `base 2`, and the
    /// first free number wins over a gap.
    #[test]
    fn the_default_world_name_counts_past_taken_names() {
        let free = |_: &str| false;
        assert_eq!(unique_world_name("New World", free), "New World");

        let one = |slug: &str| slug == "new-world";
        assert_eq!(unique_world_name("New World", one), "New World 2");

        let taken = ["new-world", "new-world-2", "new-world-4"];
        let several = |slug: &str| taken.contains(&slug);
        assert_eq!(unique_world_name("New World", several), "New World 3");
    }
}
