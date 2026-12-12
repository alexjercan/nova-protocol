//! The HUD line for a sector crossing: `SECTOR (x, y, z)` in the notice
//! column the frame the open world's observer leaves one cell for another,
//! with a dimmer `- FIRST VISIT` tail for a cell the player's chart has not
//! recorded. The cell is written as the chart view labels it. No sound of its
//! own: the column plays the interface cue on a new line. A crossing into a
//! cell outside a bounded world's [`ChartExtent`] posts nothing: that cell is
//! empty space, not a sector of the world.
//!
//! Here, and not in `nova_hud` or `nova_world_base`: the crossing is a
//! `nova_world` message and the line is a `nova_hud` message, and this is the
//! lowest crate that names both.

use bevy::prelude::*;
use nova_gameplay::prelude::{Chart, ChartExtent};
use nova_hud::prelude::HudNotice;
use nova_world::prelude::{NovaWorldSystems, SectorCrossed};
use nova_world_base::prelude::NovaWorldBaseSystems;

/// Registers [`SectorCrossed`] and [`HudNotice`] (both no-ops beside their
/// owners, so the poster stands alone) and runs
/// [`post_sector_crossing_notice`] in `Update` after
/// [`NovaWorldSystems::Observe`], which posts the crossing, and before
/// [`NovaWorldBaseSystems::Chart`], which records the entered cell: the
/// `FIRST VISIT` read must see the chart as it stood before this frame's
/// crossing.
pub struct SectorNoticePlugin;

impl Plugin for SectorNoticePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<SectorCrossed>();
        app.add_message::<HudNotice>();
        app.init_resource::<Chart>();
        app.add_systems(
            Update,
            post_sector_crossing_notice
                .after(NovaWorldSystems::Observe)
                .before(NovaWorldBaseSystems::Chart),
        );
    }
}

/// The notice for a crossing into `to`, `first_visit` when the chart had
/// not recorded that cell.
pub fn sector_notice(to: nova_events::prelude::SectorCoord, first_visit: bool) -> HudNotice {
    let notice = HudNotice::new(format!("SECTOR {to}"));
    if first_visit {
        notice.tail("- FIRST VISIT")
    } else {
        notice
    }
}

/// Post one notice per crossing this frame into a cell of the world's
/// extent.
pub fn post_sector_crossing_notice(
    mut crossings: MessageReader<SectorCrossed>,
    chart: Res<Chart>,
    extent: Option<Res<ChartExtent>>,
    mut notices: MessageWriter<HudNotice>,
) {
    for crossing in crossings.read() {
        if extent
            .as_ref()
            .is_some_and(|extent| !extent.0.contains(crossing.to))
        {
            continue;
        }
        let first_visit = !chart.has_visited(crossing.to);
        debug!(
            "hud_notice: sector {} from {}, first_visit={first_visit}",
            crossing.to, crossing.from
        );
        notices.write(sector_notice(crossing.to, first_visit));
    }
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::{SectorCoord, WorldExtentType};
    use nova_hud::prelude::HudNoticeLineType;

    use super::*;

    /// The crossing poster alone, with the chart empty.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(SectorNoticePlugin);
        app.update();
        app
    }

    fn cross(app: &mut App, from: SectorCoord, to: SectorCoord) {
        app.world_mut().write_message(SectorCrossed { from, to });
    }

    /// The notices posted this update, each with its tail as the player
    /// reads it.
    fn notices(app: &App) -> Vec<String> {
        app.world()
            .resource::<Messages<HudNotice>>()
            .iter_current_update_messages()
            .map(|notice| match &notice.line {
                HudNoticeLineType::Text { text, tail, .. } => format!("{text} | {tail}"),
                HudNoticeLineType::Pickup(_) => panic!("a sector crossing is not a pickup"),
            })
            .collect()
    }

    #[test]
    fn a_crossing_into_an_uncharted_cell_posts_first_visit() {
        let mut app = app();
        cross(&mut app, SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0));
        app.update();
        assert_eq!(notices(&app), ["SECTOR (1, 0, 0) | - FIRST VISIT"]);
    }

    #[test]
    fn a_crossing_into_a_charted_cell_posts_the_cell_alone() {
        let mut app = app();
        app.world_mut().resource_mut::<Chart>().visit(
            SectorCoord::new(1, 0, 0),
            Vec::new(),
            0,
            0.0,
        );
        cross(&mut app, SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0));
        app.update();
        assert_eq!(notices(&app), ["SECTOR (1, 0, 0) | "]);
    }

    /// A bounded world names only its own cells: the crossing out into
    /// empty space posts nothing, the crossing back in posts the cell.
    #[test]
    fn a_crossing_out_of_a_bounded_world_posts_nothing() {
        let mut app = app();
        app.insert_resource(ChartExtent(WorldExtentType::Sectors(vec![
            SectorCoord::ORIGIN,
        ])));
        cross(&mut app, SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0));
        app.update();
        assert!(notices(&app).is_empty());
        cross(&mut app, SectorCoord::new(1, 0, 0), SectorCoord::ORIGIN);
        app.update();
        assert_eq!(notices(&app), ["SECTOR (0, 0, 0) | - FIRST VISIT"]);
    }

    #[test]
    fn a_quiet_frame_posts_nothing() {
        let mut app = app();
        app.update();
        assert!(notices(&app).is_empty());
    }

    /// The chart records the entered cell in [`NovaWorldBaseSystems::Chart`]
    /// on the crossing frame when its root is live; the poster reads the
    /// chart before that.
    #[test]
    fn the_poster_reads_the_chart_before_the_crossing_is_recorded() {
        let mut app = app();
        app.add_systems(
            Update,
            (|mut chart: ResMut<Chart>| {
                chart.visit(SectorCoord::new(1, 0, 0), Vec::new(), 0, 0.0);
            })
            .in_set(NovaWorldBaseSystems::Chart),
        );
        cross(&mut app, SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0));
        app.update();
        assert_eq!(notices(&app), ["SECTOR (1, 0, 0) | - FIRST VISIT"]);
        assert!(app
            .world()
            .resource::<Chart>()
            .has_visited(SectorCoord::new(1, 0, 0)));
    }
}
