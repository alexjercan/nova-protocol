//! Diegetic flight readouts: the one speed chip parked beside the velocity
//! sphere, and the projected marker on the GOTO destination.
//!
//! The speed chip is the only ship-status chip. Its value is always the
//! ship's speed; every other ship state is a tone, a mark, a meter or an icon
//! on it, never a second line of words:
//! - the tone: the text ink in manual flight, nav cyan while the autopilot
//!   flies, a quiet slab while docked to a pair the ship does not drive, the
//!   danger tone while the pair cannot be measured;
//! - the mark at its left: an inverted `AP` while any autopilot order runs,
//!   `DK` while docked to a pair the ship does not drive;
//! - the RCS meter, 2 px under it, shown while RCS is commanded, pushing, or
//!   short of full;
//! - the job icon at its right: the front timed job the ship runs on itself
//!   (rescue call, consumable, repair, rebuild, craft, strip) as a glyph in a
//!   progress ring, with `+n` for the others ([`pick_ship_job`]).
//!
//! The autopilot's verb and phase are not shown: the path, the orbit ring and
//! the hot keybind chip already show what it flies.
//!
//! Anything measured here is an ENGINE figure - a world unit is 10 m, a speed
//! is world units per second - because it comes off a bevy transform or an
//! avian `LinearVelocity`. Readouts cross into meters once, through
//! `Meters::from_engine` / `MetersPerSecond::from_engine`, and `nova_ui::units`
//! does the formatting; nothing here converts by hand.

use avian3d::prelude::*;
use bevy::{prelude::*, ui_render::prelude::MaterialNode};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::{
    ActiveEngineRules, GameRecipes, HullStripPauseType, RefurbishmentJob,
};
use nova_ship::{
    flight::prelude::*,
    prelude::{
        CameraAuthoritySystems, DockedHelmType, DockedShip, DockingConnection, HullStripJob,
        RepairWorkType, ShipConsumableEffect, ShipCraftQueue, ShipRepairJobs, ShipRescueCall,
    },
};
use nova_ui::{
    hud::{chip_node, chip_paint, ChipText, ChipTone, ThemedChip, ThemedChipTag, CHIP_FONT},
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
    widget::{metrics, UiText},
};

use super::{
    emphasis::{grown_px, prelude::*},
    hud_keep_out::HudKeepOuts,
    hull_shell::prelude::*,
    lock_dwell_ring::prelude::*,
    screen_indicator::{fit_box, prelude::*, UiProjection},
    ship_jobs::{init_ship_job_glyphs, prelude::*},
    situation::prelude::*,
    NAV_CYAN,
};

/// The flight-status and autopilot-destination spawners with their configs, markers and
/// `FlightStatusHudPlugin`.
pub mod prelude {
    pub use super::{
        autopilot_destination_hud, flight_status_hud, speed_chip_look,
        AutopilotDestinationHudConfig, AutopilotDestinationHudMarker, AutopilotDestinationUIMarker,
        DockHelmView, FlightStatusHudConfig, FlightStatusHudMarker, FlightStatusHudPlugin,
        FlightStatusHudTargetEntity, SpeedChipLookType, SpeedChipPartType, SpeedChipState,
        SpeedChipUIMarker, DESTINATION_MARKER_PX,
    };
}

/// Fixed on-screen size (px) of the destination marker. Unlike the target
/// reticle it does not track apparent size - it marks a nav point, not a
/// silhouette. Public because the widgets that sit AROUND the marker derive
/// their placement from it rather than hand-matching a second number.
pub const DESTINATION_MARKER_PX: f32 = 24.0;

/// The speed chip is the biggest readout on the flight HUD - it is the number
/// you fly by (demo 2 `.speed`, 15 px against the family's 12).
const SPEED_FONT_PX: f32 = 15.0;

/// The `+n` count's text size (px): the chip family's.
const MORE_FONT_PX: f32 = 12.0;

/// The clear space between the projected edge of the outer gravity shell and
/// the NEAR EDGE of the speed chip (px). A fixed pixel gap rather than a world
/// distance: this is the space between a drawn sphere and a text chip, and that
/// reads the same whatever the hull behind it measures. The kit's
/// block-to-block gap.
const CHIP_SHELL_GAP_PX: f32 = metrics::GAP_L;

/// The least clear space between the speed chip and every edge of the view
/// (px): a shell too wide to stand outside of, or a chip riding low or high on
/// the screen, holds the chip this far inside the view: the HUD's screen edge
/// inset.
const CHIP_VIEW_MARGIN_PX: f32 = metrics::GAP_XL;

/// The least clear space between the speed chip and a fixed HUD panel (px): a
/// chip under a panel is unreadable. The kit's block-to-block gap.
const CHIP_PANEL_GAP_PX: f32 = metrics::GAP_L;

/// How far the speed chip rides above the ship's centre of mass (px; screen y
/// grows downward). Lifted clear of the bottom-centre keybind dock: the ship
/// sits low-centre under the chase camera, so a chip level with it landed on
/// the dock's chips. This is the demo's `.speed` band (~120 px off the bottom)
/// expressed as a ship-relative offset, so the readout stays parked on the ship
/// rather than becoming screen furniture.
const SPEED_CHIP_LIFT_PX: f32 = -90.0;

/// Half the height the chip's fitted box holds clear (px): the chip laid out
/// at its burn peak, plus the RCS meter hung [`RCS_METER_DROP_PX`] under
/// it. The box does not change with what the chip shows, so the chip does not
/// hop when the meter comes on.
const CHIP_BOX_HALF_HEIGHT_PX: f32 = 20.0;

/// Peak scale of the speed chip while the autopilot flies - demo 2's
/// `.speed.emph`. The chip lays itself out at the scale ([`grow_speed_chip`])
/// rather than taking a `UiTransform` scale, so its text is rasterized at the
/// size it shows: a transform stretched the `AP` tag's glyphs soft.
const SPEED_CHIP_EMPHASIS: f32 = 1.14;

/// The mark's height (px): it sits inside the chip's text line.
const MARK_H_PX: f32 = 14.0;

/// The mark's side padding (px), so two letters do not touch its edges.
const MARK_PAD_X_PX: f32 = 3.0;

/// The job icon's side (px): the ring's diameter.
const JOB_ICON_PX: f32 = 14.0;

/// The job ring's band (px): a hairline at the icon's size. Layout, like the
/// diameter; the paint is the job's tone.
const JOB_RING_STROKE_PX: f32 = 1.5;

/// The RCS meter's height (px).
const RCS_METER_H_PX: f32 = 2.0;

/// How far the RCS meter's bottom hangs under the chip's padding box (px):
/// clear of the 1 px border with a 1 px gap.
const RCS_METER_DROP_PX: f32 = metrics::GAP_S;

/// Marker for the ship-status chip layer; spawned by [`flight_status_hud`] and
/// carried by the layer the drive systems query.
#[derive(Component, Debug, Clone, Reflect)]
pub struct FlightStatusHudMarker;

/// The ship whose flight state this readout shows.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct FlightStatusHudTargetEntity(pub Entity);

/// Marker for the speed chip. Public so range examples can assert on where the
/// chip ended up.
#[derive(Component, Debug, Clone, Reflect)]
pub struct SpeedChipUIMarker;

/// One part of the speed chip, by what it shows. Public so examples can find
/// the part they assert on.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum SpeedChipPartType {
    /// The inverted tag at the chip's left that holds the mark.
    Mark,
    /// The mark's word, inside [`SpeedChipPartType::Mark`].
    MarkWord,
    /// The speed.
    Value,
    /// The job ring at the chip's right.
    Job,
    /// The job's glyph, inside [`SpeedChipPartType::Job`].
    JobGlyph,
    /// The `+n` count of the other jobs.
    More,
    /// The RCS meter's track under the chip.
    Rcs,
    /// The RCS meter's fill, inside [`SpeedChipPartType::Rcs`].
    RcsFill,
}

/// How the speed chip looks: its tone and its mark.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
pub enum SpeedChipLookType {
    /// Manual flight: the text ink, no mark.
    #[default]
    Manual,
    /// An autopilot order runs: nav cyan, `AP`.
    Autopilot,
    /// Docked to a pair the ship does not drive (the partner or a living
    /// station holds the helm): a quiet slab, `DK`.
    Docked,
    /// Docked to a pair that cannot be measured, so neither ship drives it:
    /// the danger tone, `DK`.
    HelmFault,
}

impl SpeedChipLookType {
    /// The word on the mark, or `None` for no mark.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            Self::Manual => None,
            Self::Autopilot => Some("AP"),
            Self::Docked | Self::HelmFault => Some("DK"),
        }
    }

    /// The chip's tone family.
    pub fn tone(self) -> ChipTone {
        match self {
            Self::Manual | Self::Docked => ChipTone::Readout,
            Self::Autopilot => ChipTone::Nav,
            Self::HelmFault => ChipTone::Threat,
        }
    }

    /// The chip's slab: quiet while docked, live otherwise.
    fn chip(self) -> ThemedChip {
        match self {
            Self::Docked => ThemedChip::quiet(self.tone()),
            _ => ThemedChip::loud(self.tone()),
        }
    }

    /// The speed's ink, which the mark is filled with too: a quiet chip
    /// writes its value in the tone's dim ink.
    fn value_ink(self) -> ChipText {
        match self {
            Self::Docked => ChipText::unit(self.tone()),
            _ => ChipText::value(self.tone()),
        }
    }
}

/// What the speed chip reads off its docked pair.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DockHelmView {
    /// The pair cannot be measured ([`DockingConnection::measurement_fault`]).
    pub fault: bool,
    /// A living station holds the helm ([`DockedHelmType::Station`]).
    pub station_held: bool,
    /// This ship drives the pair ([`DockedShip::drives`]).
    pub drives: bool,
}

/// The speed chip's look for a ship whose autopilot is `autopilot` (engaged
/// or not) and that is docked as `dock`, or not docked.
///
/// A pair that cannot be measured is a fault over everything: neither ship
/// drives then, and an ordinary `DK` would hide it. A pair the ship does not
/// drive is docked, over a maneuver left frozen off the helm, which would
/// otherwise read as live. A ship that drives its pair reads as it flies.
pub fn speed_chip_look(autopilot: bool, dock: Option<DockHelmView>) -> SpeedChipLookType {
    match dock {
        Some(dock) if dock.fault => SpeedChipLookType::HelmFault,
        Some(dock) if dock.station_held || !dock.drives => SpeedChipLookType::Docked,
        _ if autopilot => SpeedChipLookType::Autopilot,
        _ => SpeedChipLookType::Manual,
    }
}

/// What the speed chip shows this frame, written by `drive_speed_chip` and
/// painted onto the parts by `paint_speed_chip`. Public so examples can
/// assert on the chip's state rather than on its pixels.
#[derive(Component, Clone, Copy, PartialEq, Debug, Default)]
pub struct SpeedChipState {
    /// The ship's speed, or `None` once the ship is gone.
    pub speed: Option<MetersPerSecond>,
    /// The tone and the mark.
    pub look: SpeedChipLookType,
    /// The front running job, or `None`.
    pub job: Option<ShipJobIcon>,
    /// The share of the RCS magazine left while the meter shows, or `None`.
    pub rcs: Option<f32>,
}

/// Spawn-time settings for a [`flight_status_hud`] layer: the ship whose
/// state the chip reports. Not a component - consumed by
/// [`flight_status_hud`].
#[derive(Clone, Debug)]
pub struct FlightStatusHudConfig {
    /// The ship whose state the chip reports.
    pub target: Entity,
}

/// UI bundle for the ship status: one indicator layer with the speed chip,
/// anchored to the ship from spawn (it is always on). The chip's mark, job
/// icon, count and RCS meter spawn hidden, as the manual flight they start
/// in shows none of them.
pub fn flight_status_hud(config: FlightStatusHudConfig) -> impl Bundle {
    trace!("flight_status_hud: config {:?}", config);

    let hidden = |node: Node| Node {
        display: Display::None,
        ..node
    };
    let look = SpeedChipLookType::Manual;

    (
        Name::new("FlightStatusHUD"),
        FlightStatusHudMarker,
        FlightStatusHudTargetEntity(config.target),
        screen_indicator_layer(),
        children![(
            Name::new("SpeedChipUI"),
            SpeedChipUIMarker,
            SpeedChipState::default(),
            ScreenLabelType::ShipReadout,
            // The chip hugs its parts (`Content`): a fixed box would either
            // clip "1.24 km/s" or pad "0 m/s" into an empty slab.
            //
            // The spawn offset is the bare gap: until the hull has published
            // an envelope there is no shell edge to stand outside of, and
            // hugging the centre of mass for the frame or two a hull takes to
            // assemble is better than parking at a guessed radius.
            screen_indicator_node(
                ScreenIndicatorConfig {
                    anchor: Some(ScreenIndicatorAnchorKind::Entity(config.target)),
                    size: ScreenIndicatorSize::Content,
                    offset: Vec2::new(CHIP_SHELL_GAP_PX, SPEED_CHIP_LIFT_PX),
                    offscreen: ScreenIndicatorOffscreen::Hide,
                },
                chip_node(),
            ),
            chip_paint(look.tone()),
            // Grows while the autopilot is burning - the readout you are
            // actually watching during a maneuver (demo 2's `.speed.emph`).
            HudEmphasis::settle(SPEED_CHIP_EMPHASIS).laid_out(),
            HudEmphasisKey("speed_chip".to_string()),
            children![
                (
                    Name::new("SpeedChipMark"),
                    SpeedChipPartType::Mark,
                    hidden(Node {
                        height: Val::Px(MARK_H_PX),
                        padding: UiRect::horizontal(Val::Px(MARK_PAD_X_PX)),
                        align_items: AlignItems::Center,
                        ..default()
                    }),
                    ThemedChipTag {
                        fill: look.value_ink(),
                    },
                    BackgroundColor(Color::NONE),
                    children![(
                        Name::new("SpeedChipMarkWord"),
                        SpeedChipPartType::MarkWord,
                        Text::new(""),
                        // The kit's text size, not the 10 px label size: at
                        // 10 px IosevkaTerm's stems are under a pixel wide,
                        // so dark ink on the tag blends to the fill colour.
                        TextFont::from_font_size(CHIP_FONT),
                        UiText,
                        ChipText::tag(look.tone()),
                        TextColor(Color::NONE),
                    )],
                ),
                (
                    Name::new("SpeedChipValue"),
                    SpeedChipPartType::Value,
                    Text::new(""),
                    TextFont::from_font_size(SPEED_FONT_PX),
                    UiText,
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    look.value_ink(),
                    TextColor(Color::NONE),
                ),
                (
                    Name::new("SpeedChipJob"),
                    SpeedChipPartType::Job,
                    hidden(Node {
                        width: Val::Px(JOB_ICON_PX),
                        height: Val::Px(JOB_ICON_PX),
                        flex_shrink: 0.0,
                        ..default()
                    }),
                    children![(
                        Name::new("SpeedChipJobGlyph"),
                        SpeedChipPartType::JobGlyph,
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Percent(100.0),
                            height: Val::Percent(100.0),
                            ..default()
                        },
                    )],
                ),
                (
                    Name::new("SpeedChipMore"),
                    SpeedChipPartType::More,
                    hidden(Node::default()),
                    Text::new(""),
                    TextFont::from_font_size(MORE_FONT_PX),
                    UiText,
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    ChipText::unit(look.tone()),
                    TextColor(Color::NONE),
                ),
                (
                    Name::new("SpeedChipRcs"),
                    SpeedChipPartType::Rcs,
                    // Hung under the chip across its outer edge, so it adds
                    // no width and no row.
                    hidden(Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(-BORDER_W),
                        right: Val::Px(-BORDER_W),
                        bottom: Val::Px(-RCS_METER_DROP_PX),
                        height: Val::Px(RCS_METER_H_PX),
                        ..default()
                    }),
                    BackgroundColor(Color::NONE),
                    children![(
                        Name::new("SpeedChipRcsFill"),
                        SpeedChipPartType::RcsFill,
                        Node {
                            height: Val::Percent(100.0),
                            width: Val::Percent(100.0),
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                    )],
                ),
            ],
        )],
    )
}

/// Marker for the autopilot-destination marker layer (the projected pip on the
/// engaged GOTO/ORBIT destination); spawned by [`autopilot_destination_hud`].
#[derive(Component, Debug, Clone, Reflect)]
pub struct AutopilotDestinationHudMarker;

/// Marker for the inner, screen-projected marker node. Public so range
/// examples can assert on the marker's node state.
#[derive(Component, Debug, Clone, Reflect)]
pub struct AutopilotDestinationUIMarker;

/// The ship whose engaged GOTO destination this marker projects.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub(crate) struct AutopilotDestinationShipEntity(Entity);

/// Spawn-time settings for an [`autopilot_destination_hud`] layer: the ship
/// whose engaged destination the pip projects, and the marker sprite to draw.
/// Not a component - consumed by [`autopilot_destination_hud`].
#[derive(Clone, Debug)]
pub struct AutopilotDestinationHudConfig {
    /// The ship whose engaged destination the pip projects.
    pub ship: Entity,
    /// The marker sprite to draw at the destination.
    pub marker_sprite: Handle<Image>,
}

impl AutopilotDestinationHudConfig {
    /// Builds a config for the given ship and destination-marker sprite.
    pub fn new(ship: Entity, marker_sprite: Handle<Image>) -> Self {
        Self {
            ship,
            marker_sprite,
        }
    }
}

/// UI bundle for the destination marker: a screen-projected indicator on the
/// engaged GOTO destination, fixed-size and tinted, visible only while a GOTO
/// is engaged. The screen_indicator widget owns projection and visibility;
/// this module only drives the anchor from the ship's [`Autopilot`].
pub fn autopilot_destination_hud(config: AutopilotDestinationHudConfig) -> impl Bundle {
    trace!("autopilot_destination_hud: config {:?}", config);

    (
        Name::new("AutopilotDestinationHUD"),
        AutopilotDestinationHudMarker,
        AutopilotDestinationShipEntity(config.ship),
        screen_indicator_layer(),
        children![(
            Name::new("AutopilotDestinationUI"),
            AutopilotDestinationUIMarker,
            screen_indicator(ScreenIndicatorConfig {
                anchor: None,
                size: ScreenIndicatorSize::Fixed(Vec2::splat(DESTINATION_MARKER_PX)),
                offset: Vec2::ZERO,
                offscreen: ScreenIndicatorOffscreen::Hide,
            }),
            // Reuse the target sprite, tinted toward "nav" cyan so it never
            // reads as a weapons lock.
            ImageNode::new(config.marker_sprite).with_color(NAV_CYAN),
        )],
    )
}

/// Drives the diegetic flight readouts: the speed chip and the destination
/// marker anchor. Adds `drive_speed_chip` then `paint_speed_chip`,
/// `emphasize_speed_on_burn` and `drive_destination_anchor` in Update within
/// [`super::NovaHudSystems`], the job glyph masks at Startup, plus
/// `anchor_flight_chips` in PostUpdate between the chase camera and the
/// indicator projection.
#[derive(Default)]
pub struct FlightStatusHudPlugin;

impl Plugin for FlightStatusHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("FlightStatusHudPlugin: build");

        app.add_systems(Startup, init_ship_job_glyphs);
        app.add_systems(
            Update,
            (
                (drive_speed_chip, paint_speed_chip).chain(),
                emphasize_speed_on_burn,
                drive_destination_anchor,
            )
                .in_set(super::NovaHudSystems),
        );
        // Placement needs the camera pose this frame RENDERS with, so it sits
        // in the same PostUpdate slot the projection does: after the last
        // camera writer, before the indicators read the anchors. In Update the
        // camera has not moved yet and a chip parked off a projected world
        // radius would lag every zoom by a frame.
        app.add_systems(
            PostUpdate,
            anchor_flight_chips
                .after(CameraAuthoritySystems::Override)
                .before(ScreenIndicatorSystems),
        );
        // After the ease this frame, before the layout that measures it.
        app.add_systems(
            PostUpdate,
            grow_speed_chip
                .after(super::emphasis::drive_hud_emphasis)
                .before(bevy::ui::UiSystems::Layout),
        );
    }
}

/// Park the speed chip just outside the ship's outer gravity shell.
///
/// The chip used to sit a fixed 120 px right of the ship ROOT, which is beside
/// the shell only while the shell is a constant too. Both ends of that are now
/// live: the shell is sized off the hull, and the hull's centre of mass - not
/// its root origin, which on an asymmetric build is somewhere inside the
/// structure - is what both spheres are centred on.
///
/// So the chip is anchored on the centre of mass and pushed out by the
/// shell's own projected radius, plus [`CHIP_SHELL_GAP_PX`] and half the chip's
/// own width: a projected world radius tracks hull size and camera zoom
/// together, which a pixel constant cannot.
/// The OUTER radius is used even in flat space, where the gravity shell is
/// hidden, so the readout does not jump sideways when a ship leaves a well.
///
/// [`fit_box`] holds the chip's box ([`CHIP_BOX_HALF_HEIGHT_PX`] above and
/// below its row) inside the view by [`CHIP_VIEW_MARGIN_PX`] on both axes and
/// clear of every fixed HUD panel by [`CHIP_PANEL_GAP_PX`]. The fit applies
/// only while the centre of mass is on screen; off it the indicator pass hides
/// the chip, and a fit would only chase a dead point.
///
/// Whether the chip is shown at all stays with its driver: this only moves a
/// chip that is already on.
fn anchor_flight_chips(
    envelopes: Res<HudShellEnvelopes>,
    q_hud: Query<&FlightStatusHudTargetEntity, With<FlightStatusHudMarker>>,
    mut q_chip: Query<
        (
            &mut ScreenIndicatorAnchor,
            &mut ScreenIndicatorOffset,
            &ComputedNode,
            &ChildOf,
        ),
        With<SpeedChipUIMarker>,
    >,
    q_ship: Query<Option<&ComputedCenterOfMass>>,
    // UI layout runs before this frame's transform propagation, so
    // `GlobalTransform` is still last frame's. Composing the camera and the
    // ship fresh is what the indicator pass itself does, and the chip has to
    // agree with it to the pixel.
    transform_helper: TransformHelper,
    q_camera: Query<(Entity, &Camera), With<ScreenIndicatorCamera>>,
    ui_scale: Res<UiScale>,
    keep_outs: HudKeepOuts,
) {
    let Some((camera_entity, camera)) = q_camera.iter().next() else {
        return;
    };
    let Ok(camera_transform) = transform_helper.compute_global_transform(camera_entity) else {
        return;
    };
    let projection = UiProjection::new(camera, &camera_transform, &ui_scale);

    for (mut anchor, mut offset, computed, &ChildOf(hud)) in &mut q_chip {
        if anchor.is_none() {
            continue;
        }
        let Ok(ship) = q_hud.get(hud) else {
            continue;
        };
        let Ok(center_of_mass) = q_ship.get(**ship) else {
            continue;
        };
        let Ok(ship_transform) = transform_helper.compute_global_transform(**ship) else {
            continue;
        };
        let com = match center_of_mass {
            Some(center_of_mass) => ship_transform.transform_point(center_of_mass.0),
            None => ship_transform.translation(),
        };
        anchor.set_if_neq(ScreenIndicatorAnchor(Some(
            ScreenIndicatorAnchorKind::Point(com),
        )));

        // No envelope yet (a hull still assembling): the chip keeps the offset
        // it has rather than snapping to a radius nobody has measured.
        let Some(radius) = outer_shell_radius(&envelopes, **ship) else {
            continue;
        };
        // One radius along the camera's own right vector, so the projected
        // distance is the shell's on-screen radius at this zoom whatever the
        // ship's attitude.
        let edge = com + projection.right() * radius;
        let (Some(projected_com), Some(projected_edge)) =
            (projection.point(com), projection.point(edge))
        else {
            continue;
        };
        // The widget CENTRES the node on the offset point, so the gap is a
        // gap only once half the chip is added to it. `ComputedNode::size` is
        // physical and is last frame's measurement - the same one the widget
        // centres `Content` chips with - so a chip that changes length is off
        // by half that change for exactly one frame.
        let width = computed.size().x * computed.inverse_scale_factor();
        let stand_off = projected_edge.x - projected_com.x + CHIP_SHELL_GAP_PX;
        let delta = match projection.view_size() {
            Some(view)
                if projected_com.cmpge(Vec2::ZERO).all() && projected_com.cmple(view).all() =>
            {
                let left = projected_com.x + stand_off;
                let row = projected_com.y + SPEED_CHIP_LIFT_PX;
                let chip_box = Rect::new(
                    left,
                    row - CHIP_BOX_HALF_HEIGHT_PX,
                    left + width,
                    row + CHIP_BOX_HALF_HEIGHT_PX,
                );
                fit_box(
                    chip_box,
                    view,
                    CHIP_VIEW_MARGIN_PX,
                    &keep_outs.shown(view),
                    CHIP_PANEL_GAP_PX,
                )
            }
            _ => Vec2::ZERO,
        };
        offset.set_if_neq(ScreenIndicatorOffset(Vec2::new(
            stand_off + width / 2.0 + delta.x,
            SPEED_CHIP_LIFT_PX + delta.y,
        )));
    }
}

/// The jobs `ship` runs on itself, each with its ring and tone, in no order:
/// [`pick_ship_job`] picks the front one. A consumable is read only once the
/// consumable catalog is loaded, and a craft step once the recipes are.
fn running_ship_jobs(
    (jobs, call, craft, effect, strip, refurbish): (
        Option<&ShipRepairJobs>,
        Option<&ShipRescueCall>,
        Option<&ShipCraftQueue>,
        Option<&ShipConsumableEffect>,
        Option<&HullStripJob>,
        Option<&RefurbishmentJob>,
    ),
    recipes: Option<&GameRecipes>,
    consumables: Option<&ActiveEngineRules>,
) -> Vec<RunningShipJob> {
    let plain = |kind, ring| RunningShipJob {
        kind,
        ring,
        tone: ShipJobToneType::Plain,
    };
    let mut running = Vec::new();
    if let Some(call) = call {
        running.push(RunningShipJob {
            tone: ShipJobToneType::Alarm,
            ..plain(ShipJobType::Rescue, 1.0 - call.progress())
        });
    }
    if let Some((effect, consumables)) = effect.zip(consumables) {
        let repair = consumables
            .item_use(&effect.item)
            .unwrap_or_else(|| panic!("item '{}' has no compiled item-use rule", effect.item));
        running.push(plain(
            ShipJobType::Kit,
            effect.remaining_secs(repair) / repair.duration_secs,
        ));
    }
    // A rebuild job runs no clock and is instant once it runs: the strip
    // shows timed work only.
    for job in jobs.map_or(&[][..], |jobs| jobs.0.as_slice()) {
        if let RepairWorkType::Plates { .. } = job.work {
            running.push(plain(ShipJobType::Repair, job.progress()));
        }
    }
    if let Some((step, recipes)) = craft.and_then(|queue| queue.steps.first()).zip(recipes) {
        running.push(plain(
            ShipJobType::Craft,
            step.progress(recipes.design(&step.recipe)),
        ));
    }
    if let Some(strip) = strip {
        running.push(RunningShipJob {
            tone: match strip.paused {
                Some(HullStripPauseType::HoldFull { .. }) => ShipJobToneType::Held,
                None => ShipJobToneType::Plain,
            },
            ..plain(ShipJobType::Strip, strip.progress())
        });
    }
    if let Some(job) = refurbish {
        running.push(plain(ShipJobType::Refurbish, job.progress()));
    }
    running
}

/// Read the ship into its speed chip's [`SpeedChipState`] and slab: the speed,
/// the look, the front job and the RCS magazine. A dead ship clears the
/// anchor so the chip hides in the frame gap before the HUD observer despawns
/// the layer.
///
/// The speed is one number: manual flight is Newtonian, so there is no rating
/// a burn levels off against. The RCS meter shows while RCS is commanded,
/// pushing, or short of full, so a full idle magazine keeps the manual HUD
/// quiet. Every job runs on the game clock, so the ring moves only in flight.
#[expect(
    clippy::type_complexity,
    reason = "the flight, dock, RCS and job state of one ship"
)]
fn drive_speed_chip(
    q_hud: Query<&FlightStatusHudTargetEntity, With<FlightStatusHudMarker>>,
    mut q_chip: Query<
        (
            &mut ScreenIndicatorAnchor,
            &mut SpeedChipState,
            &mut ThemedChip,
            &ChildOf,
        ),
        With<SpeedChipUIMarker>,
    >,
    q_ship: Query<(
        &LinearVelocity,
        Option<&Autopilot>,
        Option<&DockedShip>,
        Option<&RcsBudget>,
        Option<&RcsIntent>,
    )>,
    q_jobs: Query<(
        Option<&ShipRepairJobs>,
        Option<&ShipRescueCall>,
        Option<&ShipCraftQueue>,
        Option<&ShipConsumableEffect>,
        Option<&HullStripJob>,
        Option<&RefurbishmentJob>,
    )>,
    q_connections: Query<&DockingConnection>,
    recipes: Option<Res<GameRecipes>>,
    consumables: Option<Res<ActiveEngineRules>>,
) {
    for (mut anchor, mut state, mut chip, &ChildOf(parent)) in &mut q_chip {
        let Ok(ship) = q_hud.get(parent) else {
            continue;
        };
        let Ok((velocity, autopilot, docked, budget, intent)) = q_ship.get(**ship) else {
            anchor.set_if_neq(ScreenIndicatorAnchor(None));
            state.set_if_neq(SpeedChipState::default());
            continue;
        };
        // Re-assert the anchor so a transient query miss cannot leave the
        // chip dark while its parts keep updating.
        anchor.set_if_neq(ScreenIndicatorAnchor(Some(
            ScreenIndicatorAnchorKind::Entity(**ship),
        )));

        let dock = docked.map(|docked| {
            let connection = q_connections.get(docked.connection).ok();
            DockHelmView {
                fault: connection.is_some_and(|c| c.measurement_fault),
                station_held: connection
                    .is_some_and(|c| matches!(c.helm, DockedHelmType::Station(_))),
                drives: docked.drives,
            }
        });
        let look = speed_chip_look(autopilot.is_some(), dock);
        let rcs = budget.and_then(|budget| {
            let commanded = intent.is_some_and(|intent| intent.0 != Vec3::ZERO);
            (commanded || budget.spent > 0.0 || budget.applied > 0.0).then(|| budget.fraction())
        });
        let running = q_jobs
            .get(**ship)
            .map(|jobs| running_ship_jobs(jobs, recipes.as_deref(), consumables.as_deref()))
            .unwrap_or_default();

        state.set_if_neq(SpeedChipState {
            speed: Some(MetersPerSecond::from_engine(velocity.length())),
            look,
            job: pick_ship_job(&running),
            rcs,
        });
        chip.set_if_neq(look.chip());
    }
}

/// The chip that owns `part`: its parent, or its grandparent for a part
/// inside another part.
fn owning_chip(
    part: Entity,
    q_up: &Query<&ChildOf>,
    q_chips: &Query<&SpeedChipState>,
) -> Option<Entity> {
    let mut at = part;
    for _ in 0..2 {
        at = q_up.get(at).ok()?.parent();
        if q_chips.contains(at) {
            return Some(at);
        }
    }
    None
}

/// Show `node` or hide it, writing it only on a change.
fn show(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// Paint the speed chip's parts from its [`SpeedChipState`]: the speed, the
/// mark, the job ring with its glyph and count, and the RCS meter. Every ink
/// comes from the theme: the chip's tone inks through [`ChipText`] and
/// [`ThemedChipTag`], the job and meter paint from the palette here, read
/// every frame so a theme flip repaints them too.
///
/// A job ring's material and a glyph's image are added the first frame the
/// app has them: an app with no render assets (a headless test) shows the
/// job's count without its art.
#[expect(
    clippy::type_complexity,
    reason = "each part carries the one paint it shows"
)]
fn paint_speed_chip(
    mut commands: Commands,
    theme: Res<ActiveUiTheme>,
    q_chips: Query<&SpeedChipState>,
    q_up: Query<&ChildOf>,
    mut q_parts: Query<(
        Entity,
        &SpeedChipPartType,
        &mut Node,
        Option<&mut Text>,
        Option<&mut ChipText>,
        Option<&mut ThemedChipTag>,
        Option<&mut BackgroundColor>,
        Option<&mut ImageNode>,
        Option<&MaterialNode<LockDwellRingMaterial>>,
    )>,
    mut materials: Option<ResMut<Assets<LockDwellRingMaterial>>>,
    glyphs: Option<Res<ShipJobGlyphs>>,
) {
    for (part, kind, mut node, text, ink, tag, fill, image, ring) in &mut q_parts {
        let Some(chip) = owning_chip(part, &q_up, &q_chips) else {
            continue;
        };
        let Ok(state) = q_chips.get(chip) else {
            continue;
        };
        let look = state.look;
        let job_color = |job: &ShipJobIcon| match job.tone {
            ShipJobToneType::Plain => look.value_ink().color(&theme),
            ShipJobToneType::Held => theme.color(UiColorType::Accent),
            ShipJobToneType::Alarm => theme.color(UiColorType::Danger),
        };
        match kind {
            SpeedChipPartType::Mark => {
                show(&mut node, look.mark().is_some());
                if let Some(mut tag) = tag {
                    tag.set_if_neq(ThemedChipTag {
                        fill: look.value_ink(),
                    });
                }
            }
            SpeedChipPartType::MarkWord => {
                if let Some(mut text) = text {
                    let word = look.mark().unwrap_or_default();
                    if text.0 != word {
                        text.0 = word.to_string();
                    }
                }
                if let Some(mut ink) = ink {
                    ink.set_if_neq(ChipText::tag(look.tone()));
                }
            }
            SpeedChipPartType::Value => {
                if let Some(mut text) = text {
                    let line = state.speed.map(nova_ui::units::speed).unwrap_or_default();
                    if text.0 != line {
                        text.0 = line;
                    }
                }
                if let Some(mut ink) = ink {
                    ink.set_if_neq(look.value_ink());
                }
            }
            SpeedChipPartType::Job => {
                show(&mut node, state.job.is_some());
                let Some(job) = state.job else {
                    continue;
                };
                let Some(materials) = materials.as_deref_mut() else {
                    continue;
                };
                let want = LockDwellRingMaterial::band(
                    job_color(&job),
                    job.ring,
                    JOB_RING_STROKE_PX,
                    JOB_ICON_PX,
                    theme.meter_track_alpha(),
                );
                let handle = ring.map(|ring| ring.0.clone());
                match handle.filter(|handle| materials.contains(handle)) {
                    Some(handle) => {
                        if materials.get(&handle).is_some_and(|m| m.data != want.data) {
                            if let Some(mut material) = materials.get_mut(&handle) {
                                *material = want;
                            }
                        }
                    }
                    None => {
                        commands
                            .entity(part)
                            .insert(MaterialNode(materials.add(want)));
                    }
                }
            }
            SpeedChipPartType::JobGlyph => {
                let (Some(job), Some(glyphs)) = (state.job, glyphs.as_deref()) else {
                    continue;
                };
                let want = ImageNode::new(glyphs.glyph(job.kind)).with_color(job_color(&job));
                match image {
                    Some(mut image) => {
                        if image.image != want.image || image.color != want.color {
                            *image = want;
                        }
                    }
                    None => {
                        commands.entity(part).insert(want);
                    }
                }
            }
            SpeedChipPartType::More => {
                let more = state.job.map_or(0, |job| job.more);
                show(&mut node, more > 0);
                if let Some(mut text) = text {
                    let line = if more > 0 {
                        format!("+{more}")
                    } else {
                        String::new()
                    };
                    if text.0 != line {
                        text.0 = line;
                    }
                }
                if let Some(mut ink) = ink {
                    ink.set_if_neq(ChipText::unit(look.tone()));
                }
            }
            SpeedChipPartType::Rcs => {
                show(&mut node, state.rcs.is_some());
                if let Some(mut fill) = fill {
                    fill.set_if_neq(BackgroundColor(
                        theme.color_alpha(UiColorType::Text, theme.meter_track_alpha()),
                    ));
                }
            }
            SpeedChipPartType::RcsFill => {
                let width = Val::Percent(state.rcs.unwrap_or(0.0).clamp(0.0, 1.0) * 100.0);
                if node.width != width {
                    node.width = width;
                }
                if let Some(mut fill) = fill {
                    fill.set_if_neq(BackgroundColor(theme.color(UiColorType::Text)));
                }
            }
        }
    }
}

/// Lay the speed chip out at its emphasis scale: the text sizes, the chip's
/// padding and gap, the mark and the job ring. The hairlines (the border and
/// the RCS meter) keep their width. The chip's [`HudEmphasis`] is
/// [`HudEmphasisDrawType::Layout`], so no transform resamples the glyphs.
fn grow_speed_chip(
    mut q_chips: Query<(Entity, &HudEmphasis, &mut Node), With<SpeedChipUIMarker>>,
    mut q_parts: Query<
        (Entity, &SpeedChipPartType, &mut Node, Option<&mut TextFont>),
        Without<SpeedChipUIMarker>,
    >,
    q_up: Query<&ChildOf>,
) {
    let mut scales = Vec::new();
    for (chip, emphasis, mut node) in &mut q_chips {
        let scale = emphasis.scale();
        scales.push((chip, scale));
        let padding = UiRect::axes(
            Val::Px(grown_px(metrics::PAD_X, scale)),
            Val::Px(grown_px(metrics::GAP_S, scale)),
        );
        let gap = Val::Px(grown_px(metrics::GAP_S, scale));
        if node.padding != padding || node.column_gap != gap {
            node.padding = padding;
            node.column_gap = gap;
        }
    }
    for (part, kind, mut node, font) in &mut q_parts {
        let Some(scale) = q_up.iter_ancestors(part).take(2).find_map(|up| {
            scales
                .iter()
                .find(|(chip, _)| *chip == up)
                .map(|(_, scale)| *scale)
        }) else {
            continue;
        };
        let font_px = match kind {
            SpeedChipPartType::MarkWord => Some(CHIP_FONT),
            SpeedChipPartType::Value => Some(SPEED_FONT_PX),
            SpeedChipPartType::More => Some(MORE_FONT_PX),
            _ => None,
        };
        if let (Some(base), Some(mut font)) = (font_px, font) {
            let size = FontSize::Px(grown_px(base, scale));
            if font.font_size != size {
                font.font_size = size;
            }
        }
        match kind {
            SpeedChipPartType::Mark => {
                let height = Val::Px(grown_px(MARK_H_PX, scale));
                let padding = UiRect::horizontal(Val::Px(grown_px(MARK_PAD_X_PX, scale)));
                if node.height != height || node.padding != padding {
                    node.height = height;
                    node.padding = padding;
                }
            }
            SpeedChipPartType::Job => {
                let side = Val::Px(grown_px(JOB_ICON_PX, scale));
                if node.width != side || node.height != side {
                    node.width = side;
                    node.height = side;
                }
            }
            _ => {}
        }
    }
}

/// Emphasize the speed chip while a maneuver is engaged:
/// during an autopilot burn the speed is the number the player is watching, so
/// it grows and settles back the moment the maneuver ends.
fn emphasize_speed_on_burn(
    situations: Res<HudSituations>,
    mut q_ui: Query<&mut HudEmphasis, With<SpeedChipUIMarker>>,
) {
    for mut emphasis in &mut q_ui {
        emphasis.set_held(situations.maneuver.is_some());
    }
}

/// Anchor the destination marker to the engaged GOTO destination; manual
/// mode, STOP, or a vanished destination clear the anchor, and the widget
/// hides the marker (including while the destination is behind the camera).
fn drive_destination_anchor(
    q_hud: Query<&AutopilotDestinationShipEntity, With<AutopilotDestinationHudMarker>>,
    mut q_ui: Query<(&mut ScreenIndicatorAnchor, &ChildOf), With<AutopilotDestinationUIMarker>>,
    q_ship: Query<&Autopilot>,
) {
    for (mut anchor, &ChildOf(parent)) in &mut q_ui {
        let Ok(ship) = q_hud.get(parent) else {
            continue;
        };

        **anchor = q_ship.get(**ship).ok().and_then(|ap| match ap.action {
            AutopilotAction::Goto { target } => Some(ScreenIndicatorAnchorKind::Entity(target)),
            AutopilotAction::GotoPos { position } => {
                Some(ScreenIndicatorAnchorKind::Point(position))
            }
            // The orbited well is the maneuver's destination.
            AutopilotAction::Orbit { well, .. } => Some(ScreenIndicatorAnchorKind::Entity(well)),
            // None has a destination to anchor on: a brake, a velocity to
            // hold and a velocity to match. A dock approach has one, but only
            // an AI helm order flies it, and the player ship takes no helm
            // order.
            AutopilotAction::Stop
            | AutopilotAction::MatchVelocity { .. }
            | AutopilotAction::MatchTarget { .. }
            | AutopilotAction::DockApproach { .. } => None,
        });
    }
}
