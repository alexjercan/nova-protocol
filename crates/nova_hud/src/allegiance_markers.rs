//! Allegiance markers: a small filled triangle
//! floating above every NON-player ship, tinted by the ship's
//! [`Allegiance`] so a mixed brawl reads friend-vs-foe at a glance - green
//! ally, red threat, grey neutral.
//!
//! The marker is a [`screen_indicator`]-anchored HUD node (the same
//! world-anchor -> UI projection every other overlay uses), one per ship,
//! on the `beacon_chips` observer template. It hides off-screen
//! ([`ScreenIndicatorOffscreen::Hide`]): pointing at off-screen ships is the
//! edge indicators' job, this is a glance cue for what is on screen.
//!
//! The triangle itself is a pure CSS-border-triangle: a zero-CONTENT node
//! (`BoxSizing::ContentBox`, so width/height 0 is the content box and the
//! borders extend OUTSIDE it) whose top border is coloured and whose
//! left/right borders are transparent. Bevy's UI border shader draws each
//! side's colour only in its mitered wedge (`nearest_border_active` in
//! bevy_ui_render), so a coloured top border over a zero-size node renders
//! as a downward-pointing filled triangle - no art asset. `ContentBox` is
//! load-bearing: Bevy defaults nodes to `BoxSizing::BorderBox`, under which
//! a 0x0 node would collapse its borders to nothing.
//!
//! ## Spawn-order note (why colour/player-ness are NOT read at spawn)
//!
//! `Allegiance` and [`PlayerSpaceshipMarker`] are BOTH required components of
//! the controller markers ([`PlayerSpaceshipMarker`] requires
//! `Allegiance::Player`, `AISpaceshipMarker` requires `Allegiance::Enemy`),
//! and those markers are inserted by a DEFERRED command inside nova_scenario's
//! own `Add<SpaceshipRootMarker>` observer - so at the moment THIS module's
//! `Add<SpaceshipRootMarker>` observer runs, neither is present yet. Reading
//! them there would mis-colour every ship grey and mark the player. Instead:
//! spawn the marker for every ship on `Add<SpaceshipRootMarker>` (grey
//! default), despawn the player's the moment its [`PlayerSpaceshipMarker`]
//! lands, and colour from [`Allegiance`] via change detection - which fires
//! when the requirement default lands at spawn-settle AND on a runtime
//! `SetAllegiance` flip (neutral-until-provoked). `SpaceshipController::None`
//! ships never get a controller marker, so they keep the grey default unless
//! they carry an authored allegiance.
//!
//! Instrument tier: combat-relevant, on with the HUD and cleared at the
//! cinematic level. Deliberately NOT contextual: the
//! accepted ruleset does not cover always-on allegiance triangles either way,
//! so they are left as they are pending the owner's playtest call.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::AIDetection;
use nova_ui::{
    hud::ChipTone,
    theme::{semantic, ActiveUiTheme},
    widget::{ThemedRadius, UiText},
};

use super::{screen_indicator::prelude::*, HudTier, PresentationClock};

/// The allegiance marker components, the `allegiance_color` helper and `AllegianceMarkerHudPlugin`.
pub mod prelude {
    pub use super::{
        allegiance_color, AllegianceMarkerDetectionBadgeMarker,
        AllegianceMarkerDetectionFillMarker, AllegianceMarkerDetectionLabelMarker,
        AllegianceMarkerDetectionMarker, AllegianceMarkerDetectionTrackMarker,
        AllegianceMarkerHudMarker, AllegianceMarkerHudPlugin, AllegianceMarkerTargetEntity,
        AllegianceMarkerTriangleMarker, AllegianceMarkerWreckChevronMarker,
        AllegianceMarkerWreckStrokeMarker,
    };
}

/// Ally green: the player's side (the player's own AI wingmen included).
const ALLY_GREEN: Color = semantic::ALLY;
/// Threat red: hostile ships and full detection alerts.
const THREAT_RED: Color = semantic::THREAT;
/// Neutral grey: bystanders and ships with no allegiance at all.
const NEUTRAL_GREY: Color = semantic::NEUTRAL;
/// Suspicion amber: enemy building detection progress before full alert.
const SUSPICION_AMBER: Color = semantic::OBJECTIVE;

/// Half the triangle's base width (px); the coloured left/right borders.
const TRIANGLE_HALF_WIDTH_PX: f32 = 7.0;
/// The triangle's height (px); the coloured top border.
const TRIANGLE_HEIGHT_PX: f32 = 9.0;

/// The indicator node's fixed footprint: the triangle's border box
/// (`2 * half_width` wide, `height` tall), so the triangle child fills it
/// exactly and centres on the ship's projected point.
const MARKER_SIZE: Vec2 = Vec2::new(2.0 * TRIANGLE_HALF_WIDTH_PX, TRIANGLE_HEIGHT_PX);

/// Enemy-anchored stealth/detection indicator geometry stacked directly above
/// the ship's chevron.
const DETECTION_WRAPPER_WIDTH_PX: f32 = 120.0;
const DETECTION_ABOVE_TRIANGLE_PX: f32 = TRIANGLE_HEIGHT_PX + 5.0;
const DETECTION_BAR_WIDTH_PX: f32 = 36.0;
const DETECTION_BAR_HEIGHT_PX: f32 = 5.0;
const DETECTION_FONT_PX: f32 = 12.0;
const DETECTION_PULSE_HZ: f32 = 2.2;
const DETECTION_PULSE_MIN_ALPHA: f32 = 0.72;

/// Hollow wreck chevron stroke geometry. Two diagonal bars form a down-pointing
/// V over the same footprint as the solid allegiance triangle.
const WRECK_STROKE_THICKNESS_PX: f32 = 2.0;
const WRECK_STROKE_LENGTH_PX: f32 = 11.4;
const WRECK_STROKE_ANGLE_DEG: f32 = 52.1;

/// How the triangle stands off the hull it points at: straight up, a small
/// visual gap beyond the ship's projected silhouette, never closer to the
/// projected centre than the 40 px it has always floated at.
///
/// The floor keeps the composition on a distant contact, which is the picture
/// the fixed 40 px was authored for; the gap is what keeps it OFF a carrier,
/// whose silhouette at boarding range is hundreds of pixels across and used to
/// swallow the marker amidships.
const MARKER_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: Vec2::NEG_Y,
    gap_px: 12.0,
    min_px: 40.0,
};

/// [`MARKER_CLEARANCE`] measured to the triangle's TOP instead of its centre:
/// where a widget that stands above the triangle starts.
pub(crate) const MARKER_TOP_CLEARANCE: ScreenIndicatorClearance = ScreenIndicatorClearance {
    direction: MARKER_CLEARANCE.direction,
    gap_px: MARKER_CLEARANCE.gap_px + MARKER_SIZE.y,
    min_px: MARKER_CLEARANCE.min_px + MARKER_SIZE.y / 2.0,
};

/// The allegiance tint for a ship's marker. `None` (a ship carrying no
/// [`Allegiance`] at all) reads as neutral, same as an explicit
/// `Allegiance::Neutral` - a bystander either way.
pub fn allegiance_color(allegiance: Option<&Allegiance>) -> Color {
    match allegiance {
        Some(Allegiance::Player) => ALLY_GREEN,
        Some(Allegiance::Enemy) => THREAT_RED,
        Some(Allegiance::Neutral) | None => NEUTRAL_GREY,
    }
}

/// Marker for one allegiance-marker layer (one per non-player ship).
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerHudMarker;

/// The ship entity a marker layer (or its triangle) tracks.
#[derive(Component, Debug, Clone, Copy, Deref, DerefMut, Reflect)]
pub struct AllegianceMarkerTargetEntity(pub Entity);

/// Marker for the triangle node itself (the recolour system's target). It
/// also carries [`AllegianceMarkerTargetEntity`] so recolour can map a
/// changed ship straight to its triangle without walking the layer tree.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerTriangleMarker;

/// Container for the hollow chevron shown when the tracked ship is neutralized.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerWreckChevronMarker;

/// One diagonal stroke of a hollow neutralized-wreck chevron.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerWreckStrokeMarker;

/// Root container for the enemy-anchored suspicion/detection indicator stacked
/// above a ship's allegiance chevron. Hidden whenever detection progress is 0
/// or the ship is neutralized.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerDetectionMarker;

/// Compact badge pill (`?` while building suspicion, `! DETECTED` at full alert).
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerDetectionBadgeMarker;

/// Label text inside [`AllegianceMarkerDetectionBadgeMarker`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerDetectionLabelMarker;

/// Background track for the filling stealth progress bar.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerDetectionTrackMarker;

/// Filling inner bar whose width tracks `AIDetection::progress_for(player)`.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AllegianceMarkerDetectionFillMarker;

/// The down-pointing filled triangle node: a zero-content `ContentBox` node
/// whose top border is the allegiance colour and whose left/right borders are
/// transparent, so Bevy's mitered border shader draws it as a filled triangle
/// pointing down. See the module docs for why `ContentBox` is load-bearing.
fn allegiance_triangle_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Val::Px(0.0),
        top: Val::Px(0.0),
        // Zero CONTENT box: the borders below become the whole visible shape.
        width: Val::Px(0.0),
        height: Val::Px(0.0),
        box_sizing: BoxSizing::ContentBox,
        border: UiRect {
            left: Val::Px(TRIANGLE_HALF_WIDTH_PX),
            right: Val::Px(TRIANGLE_HALF_WIDTH_PX),
            top: Val::Px(TRIANGLE_HEIGHT_PX),
            bottom: Val::Px(0.0),
        },
        ..default()
    }
}

/// The border colours for a triangle of allegiance `color`: only the top
/// border is painted (the visible triangle), the rest transparent.
fn allegiance_triangle_border(color: Color) -> BorderColor {
    BorderColor {
        top: color,
        left: Color::NONE,
        right: Color::NONE,
        bottom: Color::NONE,
    }
}

/// A hollow down-pointing V. It replaces the solid triangle for a neutralized
/// ship while retaining the ship's allegiance color.
fn wreck_chevron(ship: Entity, color: Color) -> impl Bundle {
    let stroke = |left: f32, degrees: f32| {
        (
            AllegianceMarkerWreckStrokeMarker,
            AllegianceMarkerTargetEntity(ship),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(left),
                top: Val::Px((TRIANGLE_HEIGHT_PX - WRECK_STROKE_THICKNESS_PX) / 2.0),
                width: Val::Px(WRECK_STROKE_LENGTH_PX),
                height: Val::Px(WRECK_STROKE_THICKNESS_PX),
                ..default()
            },
            UiTransform {
                rotation: Rot2::degrees(degrees),
                ..default()
            },
            BackgroundColor(color),
            Pickable::IGNORE,
        )
    };

    (
        Name::new("AllegianceMarkerWreckChevron"),
        AllegianceMarkerWreckChevronMarker,
        AllegianceMarkerTargetEntity(ship),
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(MARKER_SIZE.x),
            height: Val::Px(MARKER_SIZE.y),
            ..default()
        },
        Visibility::Hidden,
        Pickable::IGNORE,
        children![
            stroke(-2.2, WRECK_STROKE_ANGLE_DEG),
            stroke(4.8, -WRECK_STROKE_ANGLE_DEG),
        ],
    )
}

/// Enemy-anchored suspicion/detection stack floating directly above the
/// chevron: a compact `?` / `! DETECTED` badge over a filling progress bar.
/// Starts hidden so unaware ships show only their clean allegiance triangle.
fn detection_indicator(ship: Entity) -> impl Bundle {
    (
        Name::new("AllegianceMarkerDetection"),
        AllegianceMarkerDetectionMarker,
        AllegianceMarkerTargetEntity(ship),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px((MARKER_SIZE.x - DETECTION_WRAPPER_WIDTH_PX) / 2.0),
            bottom: Val::Px(DETECTION_ABOVE_TRIANGLE_PX),
            width: Val::Px(DETECTION_WRAPPER_WIDTH_PX),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(2.0),
            ..default()
        },
        Visibility::Hidden,
        Pickable::IGNORE,
        children![
            (
                Name::new("AllegianceMarkerDetectionBadge"),
                AllegianceMarkerDetectionBadgeMarker,
                AllegianceMarkerTargetEntity(ship),
                Node {
                    padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                ThemedRadius::control(),
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::NONE),
                Pickable::IGNORE,
                children![(
                    Name::new("AllegianceMarkerDetectionLabel"),
                    AllegianceMarkerDetectionLabelMarker,
                    AllegianceMarkerTargetEntity(ship),
                    Text::default(),
                    TextFont::from_font_size(DETECTION_FONT_PX),
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    UiText,
                    TextColor(Color::NONE),
                    Node {
                        flex_shrink: 0.0,
                        ..default()
                    },
                    Pickable::IGNORE,
                )],
            ),
            (
                Name::new("AllegianceMarkerDetectionTrack"),
                AllegianceMarkerDetectionTrackMarker,
                AllegianceMarkerTargetEntity(ship),
                Node {
                    width: Val::Px(DETECTION_BAR_WIDTH_PX),
                    height: Val::Px(DETECTION_BAR_HEIGHT_PX),
                    border: UiRect::all(Val::Px(1.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(semantic::BACKDROP),
                BorderColor::all(Color::NONE),
                Pickable::IGNORE,
                children![(
                    Name::new("AllegianceMarkerDetectionFill"),
                    AllegianceMarkerDetectionFillMarker,
                    AllegianceMarkerTargetEntity(ship),
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    Pickable::IGNORE,
                )],
            ),
        ],
    )
}

/// UI bundle for one ship's allegiance-marker layer: the screen-projected
/// indicator anchored to the ship, floated above the hull and hidden
/// off-screen, with the coloured triangle as its content.
fn allegiance_marker_hud(ship: Entity, color: Color) -> impl Bundle {
    (
        Name::new("AllegianceMarkerHUD"),
        AllegianceMarkerHudMarker,
        AllegianceMarkerTargetEntity(ship),
        HudTier::Instrument,
        screen_indicator_layer(),
        children![(
            Name::new("AllegianceMarkerUI"),
            screen_indicator(ScreenIndicatorConfig {
                anchor: Some(ScreenIndicatorAnchorKind::Entity(ship)),
                size: ScreenIndicatorSize::Fixed(MARKER_SIZE),
                offset: Vec2::ZERO,
                offscreen: ScreenIndicatorOffscreen::Hide,
            }),
            MARKER_CLEARANCE,
            children![
                (
                    Name::new("AllegianceMarkerTriangle"),
                    AllegianceMarkerTriangleMarker,
                    AllegianceMarkerTargetEntity(ship),
                    allegiance_triangle_node(),
                    allegiance_triangle_border(color),
                    Visibility::Inherited,
                    Pickable::IGNORE,
                ),
                wreck_chevron(ship, color),
                detection_indicator(ship),
            ],
        )],
    )
}

/// Draws an allegiance-coloured marker above every non-player ship. Active
/// ships use a solid triangle; neutralized wrecks use a hollow chevron.
#[derive(Default)]
pub struct AllegianceMarkerHudPlugin;

impl Plugin for AllegianceMarkerHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("AllegianceMarkerHudPlugin: build");

        app.register_type::<AllegianceMarkerHudMarker>();
        app.register_type::<AllegianceMarkerTargetEntity>();
        app.register_type::<AllegianceMarkerTriangleMarker>();
        app.register_type::<AllegianceMarkerWreckChevronMarker>();
        app.register_type::<AllegianceMarkerWreckStrokeMarker>();
        app.register_type::<AllegianceMarkerDetectionMarker>();
        app.register_type::<AllegianceMarkerDetectionBadgeMarker>();
        app.register_type::<AllegianceMarkerDetectionLabelMarker>();
        app.register_type::<AllegianceMarkerDetectionTrackMarker>();
        app.register_type::<AllegianceMarkerDetectionFillMarker>();

        app.add_observer(setup_allegiance_marker);
        app.add_observer(remove_allegiance_marker);
        app.add_observer(restore_left_hull_allegiance_marker);
        app.add_systems(
            Update,
            (
                despawn_player_allegiance_markers,
                recolor_allegiance_markers,
                show_neutralized_wreck_chevrons,
                update_allegiance_detection.after(recolor_allegiance_markers),
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Every ship grows a marker the moment it spawns, grey by default. The
/// colour is fixed up by `recolor_allegiance_markers` the instant the ship's
/// `Allegiance` lands (see the module docs: it is not present yet here). The
/// player's marker is removed by `despawn_player_allegiance_markers` once its
/// `PlayerSpaceshipMarker` lands.
fn setup_allegiance_marker(add: On<Add<SpaceshipRootMarker>>, mut commands: Commands) {
    let ship = add.entity;
    trace!("setup_allegiance_marker: ship {:?}", ship);
    commands.spawn(allegiance_marker_hud(ship, NEUTRAL_GREY));
}

/// The marker layer dies with its ship (death despawns the ship, scenario
/// unload - any removal path).
fn remove_allegiance_marker(
    remove: On<Remove<SpaceshipRootMarker>>,
    mut commands: Commands,
    q_layers: Query<(Entity, &AllegianceMarkerTargetEntity), With<AllegianceMarkerHudMarker>>,
) {
    let ship = remove.entity;
    for (layer, target) in &q_layers {
        if **target == ship {
            trace!("remove_allegiance_marker: despawning layer {:?}", layer);
            commands.entity(layer).despawn();
        }
    }
}

/// The hull a Switch leaves shows a marker again, as every ship but the
/// player's does. Its colour is fixed up by `recolor_allegiance_markers`,
/// which reads the allegiance marked changed here.
fn restore_left_hull_allegiance_marker(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    switch: Option<Res<PlayerControlSwitch>>,
    mut q_allegiance: Query<&mut Allegiance>,
    mut commands: Commands,
) {
    if !switch.is_some_and(|switch| switch.active()) {
        return;
    }
    let ship = remove.entity;
    commands.spawn(allegiance_marker_hud(ship, NEUTRAL_GREY));
    if let Ok(mut allegiance) = q_allegiance.get_mut(ship) {
        allegiance.set_changed();
    }
}

/// The player's own ship shows no marker (you know where you are, and the
/// screen centre stays clean). This is a SYSTEM, not an `Add` observer,
/// deliberately: `PlayerSpaceshipMarker` and `SpaceshipRootMarker` can land
/// in one spawn (the marker `#[require]`s the root), and an `Add` observer
/// would run before `setup_allegiance_marker`'s deferred spawn command has
/// flushed - it would find no layer to despawn and the player would keep its
/// marker. Running on `Added<PlayerSpaceshipMarker>` in Update instead defers
/// past that flush, so the just-spawned layer is always visible to despawn.
/// The indicator starts hidden and this runs the same frame, so nothing
/// flashes at screen centre.
fn despawn_player_allegiance_markers(
    q_new_players: Query<Entity, Added<PlayerSpaceshipMarker>>,
    q_layers: Query<(Entity, &AllegianceMarkerTargetEntity), With<AllegianceMarkerHudMarker>>,
    mut commands: Commands,
) {
    for ship in &q_new_players {
        for (layer, target) in &q_layers {
            if **target == ship {
                trace!(
                    "despawn_player_allegiance_markers: despawning the player's marker {:?}",
                    layer
                );
                commands.entity(layer).despawn();
            }
        }
    }
}

/// Compute the player-relative allegiance tint for `ship`.
fn ship_marker_color(
    player_entity: Entity,
    ship: Entity,
    allegiance: Option<&Allegiance>,
    retaliation: Option<&RetaliationTarget>,
) -> Color {
    let viewer = HostilityParty {
        entity: player_entity,
        allegiance: Some(&Allegiance::Player),
        retaliation: None,
        civilization: None,
    };
    let contact = HostilityParty {
        entity: ship,
        allegiance,
        retaliation,
        civilization: None,
    };
    match ship_hostility(viewer, contact) {
        HostilityType::Hostile => THREAT_RED,
        HostilityType::Own | HostilityType::Neutral => allegiance_color(allegiance),
    }
}

/// Recolour a ship's triangle whenever its `Allegiance` or its
/// [`RetaliationTarget`] changes. `Changed` fires when the requirement-default
/// allegiance lands at spawn-settle (so the grey spawn default becomes the
/// real colour) AND on a runtime `SetAllegiance` flip (a neutral-until-provoked
/// hauler turning red). A Neutral ship answering the player's fire reads red
/// to the player through [`ship_hostility`] while it does, and grey again once
/// it lets go; one answering another ship stays grey. A ship that never
/// carries an `Allegiance` keeps the grey spawn default.
#[expect(
    clippy::type_complexity,
    reason = "one change filter over the two components the tint reads"
)]
fn recolor_allegiance_markers(
    q_player: Query<Entity, With<PlayerSpaceshipMarker>>,
    q_ships: Query<
        (Entity, &Allegiance, Option<&RetaliationTarget>),
        (
            Or<(Changed<Allegiance>, Changed<RetaliationTarget>)>,
            With<SpaceshipRootMarker>,
        ),
    >,
    mut q_triangles: Query<
        (&AllegianceMarkerTargetEntity, &mut BorderColor),
        With<AllegianceMarkerTriangleMarker>,
    >,
    mut q_wreck_strokes: Query<
        (&AllegianceMarkerTargetEntity, &mut BackgroundColor),
        With<AllegianceMarkerWreckStrokeMarker>,
    >,
) {
    let player_entity = q_player.iter().next().unwrap_or(Entity::PLACEHOLDER);
    for (ship, allegiance, retaliation) in &q_ships {
        let color = ship_marker_color(player_entity, ship, Some(allegiance), retaliation);
        for (target, mut border) in &mut q_triangles {
            if **target == ship && border.top != color {
                border.top = color;
            }
        }
        for (target, mut background) in &mut q_wreck_strokes {
            if **target == ship && background.0 != color {
                background.0 = color;
            }
        }
    }
}

/// Swap the solid allegiance triangle for a hollow chevron when a ship becomes
/// neutralized. The ship stays lockable and keeps its allegiance color.
fn show_neutralized_wreck_chevrons(
    q_neutralized: Query<(), With<NeutralizedMarker>>,
    mut q_triangles: Query<
        (&AllegianceMarkerTargetEntity, &mut Visibility),
        (
            With<AllegianceMarkerTriangleMarker>,
            Without<AllegianceMarkerWreckChevronMarker>,
        ),
    >,
    mut q_chevrons: Query<
        (&AllegianceMarkerTargetEntity, &mut Visibility),
        (
            With<AllegianceMarkerWreckChevronMarker>,
            Without<AllegianceMarkerTriangleMarker>,
        ),
    >,
) {
    for (target, mut visibility) in &mut q_triangles {
        let next = if q_neutralized.contains(**target) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(next);
    }
    for (target, mut visibility) in &mut q_chevrons {
        let next = if q_neutralized.contains(**target) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(next);
    }
}

/// Visual state computed for one enemy's anchored detection indicator.
#[derive(Clone, Copy, Debug, PartialEq)]
enum DetectionCueState {
    Hidden,
    Suspicious { fill_pct: f32 },
    Detected { pulse_alpha: f32 },
}

fn detection_cue_state(progress: f32, neutralized: bool, clock_secs: f32) -> DetectionCueState {
    if neutralized || progress <= 0.0 {
        return DetectionCueState::Hidden;
    }
    if progress >= 1.0 {
        let wave = 0.5 + 0.5 * (clock_secs * std::f32::consts::TAU * DETECTION_PULSE_HZ).sin();
        let pulse_alpha = DETECTION_PULSE_MIN_ALPHA + (1.0 - DETECTION_PULSE_MIN_ALPHA) * wave;
        return DetectionCueState::Detected { pulse_alpha };
    }
    DetectionCueState::Suspicious {
        fill_pct: (progress * 100.0).clamp(1.0, 99.0),
    }
}

/// Drive each ship's enemy-anchored suspicion/detection indicator directly from
/// its [`AIDetection::progress_for`] against the player.
///
/// - `progress <= 0.0` (or neutralized): indicator stays hidden and the
///   chevron keeps its normal allegiance color.
/// - `0.0 < progress < 1.0`: shows an amber `?` badge + filling meter above
///   the chevron and tints the chevron amber while suspicion climbs.
/// - `progress >= 1.0`: snaps to pulsing threat red `! DETECTED` + full red
///   bar and bright red chevron on that specific enemy.
#[expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "one system owns the five co-located indicator parts on each ship marker"
)]
fn update_allegiance_detection(
    clock: Option<Res<PresentationClock>>,
    theme: Res<ActiveUiTheme>,
    q_player: Query<Entity, With<PlayerSpaceshipMarker>>,
    q_ships: Query<(
        Option<&AIDetection>,
        Option<&Allegiance>,
        Option<&RetaliationTarget>,
        Option<&NeutralizedMarker>,
    )>,
    mut q_roots: Query<
        (&AllegianceMarkerTargetEntity, &mut Visibility),
        With<AllegianceMarkerDetectionMarker>,
    >,
    mut q_badges: Query<
        (
            &AllegianceMarkerTargetEntity,
            &mut BackgroundColor,
            &mut BorderColor,
        ),
        (
            With<AllegianceMarkerDetectionBadgeMarker>,
            Without<AllegianceMarkerTriangleMarker>,
            Without<AllegianceMarkerDetectionTrackMarker>,
            Without<AllegianceMarkerDetectionFillMarker>,
        ),
    >,
    mut q_labels: Query<
        (&AllegianceMarkerTargetEntity, &mut Text, &mut TextColor),
        With<AllegianceMarkerDetectionLabelMarker>,
    >,
    mut q_tracks: Query<
        (&AllegianceMarkerTargetEntity, &mut BorderColor),
        (
            With<AllegianceMarkerDetectionTrackMarker>,
            Without<AllegianceMarkerTriangleMarker>,
            Without<AllegianceMarkerDetectionBadgeMarker>,
        ),
    >,
    mut q_fills: Query<
        (
            &AllegianceMarkerTargetEntity,
            &mut Node,
            &mut BackgroundColor,
        ),
        (
            With<AllegianceMarkerDetectionFillMarker>,
            Without<AllegianceMarkerDetectionBadgeMarker>,
        ),
    >,
    mut q_triangles: Query<
        (&AllegianceMarkerTargetEntity, &mut BorderColor),
        (
            With<AllegianceMarkerTriangleMarker>,
            Without<AllegianceMarkerDetectionBadgeMarker>,
            Without<AllegianceMarkerDetectionTrackMarker>,
        ),
    >,
) {
    let player_entity = q_player.single().ok();
    let clock_secs = clock.map_or(0.0, |c| c.secs());

    let state_for = |ship: Entity| -> (DetectionCueState, Color) {
        let Ok((detection, allegiance, retaliation, neutralized)) = q_ships.get(ship) else {
            return (DetectionCueState::Hidden, NEUTRAL_GREY);
        };
        let progress = match (player_entity, detection) {
            (Some(player), Some(det)) => det.progress_for(player),
            _ => 0.0,
        };
        let state = detection_cue_state(progress, neutralized.is_some(), clock_secs);
        let base_color = ship_marker_color(
            player_entity.unwrap_or(Entity::PLACEHOLDER),
            ship,
            allegiance,
            retaliation,
        );
        (state, base_color)
    };

    for (target, mut visibility) in &mut q_roots {
        let (state, _) = state_for(**target);
        let next = match state {
            DetectionCueState::Hidden => Visibility::Hidden,
            DetectionCueState::Suspicious { .. } | DetectionCueState::Detected { .. } => {
                Visibility::Inherited
            }
        };
        visibility.set_if_neq(next);
    }

    for (target, mut bg, mut border) in &mut q_badges {
        let (state, _) = state_for(**target);
        match state {
            DetectionCueState::Hidden => {}
            DetectionCueState::Suspicious { .. } => {
                let fill = ChipTone::Amber.fill();
                let edge = ChipTone::Amber.border(&theme);
                if bg.0 != fill {
                    bg.0 = fill;
                }
                if border.top != edge {
                    *border = BorderColor::all(edge);
                }
            }
            DetectionCueState::Detected { pulse_alpha } => {
                let fill = ChipTone::Threat.fill();
                let edge = ChipTone::Threat.border(&theme);
                let pulsed_edge = edge.with_alpha(edge.alpha() * pulse_alpha);
                if bg.0 != fill {
                    bg.0 = fill;
                }
                if border.top != pulsed_edge {
                    *border = BorderColor::all(pulsed_edge);
                }
            }
        }
    }

    for (target, mut text, mut color) in &mut q_labels {
        let (state, _) = state_for(**target);
        match state {
            DetectionCueState::Hidden => {}
            DetectionCueState::Suspicious { .. } => {
                if text.0 != "?" {
                    text.0.clear();
                    text.0.push('?');
                }
                let ink = ChipTone::Amber.text(&theme);
                if color.0 != ink {
                    color.0 = ink;
                }
            }
            DetectionCueState::Detected { pulse_alpha } => {
                if text.0 != "! DETECTED" {
                    text.0.clear();
                    text.0.push_str("! DETECTED");
                }
                let ink = ChipTone::Threat.text(&theme);
                let pulsed = ink.with_alpha(ink.alpha() * pulse_alpha);
                if color.0 != pulsed {
                    color.0 = pulsed;
                }
            }
        }
    }

    for (target, mut border) in &mut q_tracks {
        let (state, _) = state_for(**target);
        let edge = match state {
            DetectionCueState::Hidden => continue,
            DetectionCueState::Suspicious { .. } => ChipTone::Amber.border(&theme),
            DetectionCueState::Detected { pulse_alpha } => {
                let edge = ChipTone::Threat.border(&theme);
                edge.with_alpha(edge.alpha() * pulse_alpha)
            }
        };
        if border.top != edge {
            *border = BorderColor::all(edge);
        }
    }

    for (target, mut node, mut bg) in &mut q_fills {
        let (state, _) = state_for(**target);
        match state {
            DetectionCueState::Hidden => {
                if node.width != Val::Percent(0.0) {
                    node.width = Val::Percent(0.0);
                }
            }
            DetectionCueState::Suspicious { fill_pct } => {
                let width = Val::Percent(fill_pct);
                if node.width != width {
                    node.width = width;
                }
                if bg.0 != SUSPICION_AMBER {
                    bg.0 = SUSPICION_AMBER;
                }
            }
            DetectionCueState::Detected { pulse_alpha } => {
                let width = Val::Percent(100.0);
                if node.width != width {
                    node.width = width;
                }
                let fill = THREAT_RED.with_alpha(THREAT_RED.alpha() * pulse_alpha);
                if bg.0 != fill {
                    bg.0 = fill;
                }
            }
        }
    }

    for (target, mut border) in &mut q_triangles {
        let (state, base_color) = state_for(**target);
        let triangle_color = match state {
            DetectionCueState::Hidden => base_color,
            DetectionCueState::Suspicious { .. } => SUSPICION_AMBER,
            DetectionCueState::Detected { .. } => THREAT_RED,
        };
        if border.top != triangle_color {
            border.top = triangle_color;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn detection_cue_state_maps_unaware_suspicious_detected_and_neutralized() {
        assert_eq!(
            detection_cue_state(0.0, false, 0.0),
            DetectionCueState::Hidden
        );
        assert_eq!(
            detection_cue_state(0.5, false, 0.0),
            DetectionCueState::Suspicious { fill_pct: 50.0 }
        );
        match detection_cue_state(1.0, false, 0.0) {
            DetectionCueState::Detected { pulse_alpha } => {
                assert!(
                    (DETECTION_PULSE_MIN_ALPHA..=1.0).contains(&pulse_alpha),
                    "pulse_alpha {pulse_alpha} should stay within pulse band"
                );
            }
            other => panic!("expected Detected at progress 1.0, got {other:?}"),
        }
        assert_eq!(
            detection_cue_state(1.0, true, 0.0),
            DetectionCueState::Hidden,
            "neutralized enemy must hide its detection indicator"
        );
    }

    #[test]
    fn unaware_enemy_marker_keeps_detection_indicator_hidden_and_triangle_red() {
        let mut world = World::new();
        world.init_resource::<ActiveUiTheme>();
        let _player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let enemy = world
            .spawn((
                SpaceshipRootMarker,
                Allegiance::Enemy,
                AIDetection::new(4.0, 3.0),
            ))
            .id();
        world.spawn(allegiance_marker_hud(enemy, THREAT_RED));

        world.run_system_once(update_allegiance_detection).unwrap();

        let mut q_root =
            world.query_filtered::<&Visibility, With<AllegianceMarkerDetectionMarker>>();
        assert_eq!(*q_root.single(&world).unwrap(), Visibility::Hidden);

        let mut q_tri =
            world.query_filtered::<&BorderColor, With<AllegianceMarkerTriangleMarker>>();
        assert_eq!(q_tri.single(&world).unwrap().top, THREAT_RED);
    }
}
