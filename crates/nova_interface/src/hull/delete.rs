//! The Hull pane's Delete action: take a selected section off the player
//! ship for good while it is docked at a station that refits.
//!
//! One rule, [`plan_hull_delete`], answers both the panel and the act: the
//! dock must offer Refit, the section must not be the port the dock holds
//! by, [`remove_build_fault`] must find no new fault, and the parts the strip
//! rule gives back ([`plan_section_yield`] at the section's health share)
//! must fit in the hold. [`update_hull_delete_verdict`] runs it for the
//! selection every frame. In a [`SectionDeleteRefusal`], [`delete_gate`]
//! hides Remove away from a dock that refits and disables it for every other
//! cause, which only Remove's tooltip names. A refusal still carries the
//! parts the strip rule gives back ([`StripTarget::parts`]), so the panel
//! draws them. For a split the Hull view outlines the sections that would
//! lose the dock ([`SectionDeleteRefusal::severed`]) in the Danger colour.
//!
//! The `hull_delete` key and the enabled button raise a
//! [`SectionDeleteCommand`]; a refused key does nothing.
//! [`apply_hull_delete_commands`] plans it again: the parts go in the hold,
//! one `Stripped` report names the player ship as the hull, and the
//! [`SectionRemoveRequest`] takes the section off and re-clads the hull round
//! the hole.
//!
//! Touch this module when changing what Delete gives back or refuses.

use std::collections::BTreeMap;

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::prelude::VerbGate;

use super::{
    rebuild::{ResolvedSite, StationSite},
    scene::HullRuntime,
    sections::design_section_code,
};

/// A request to delete one live section of the player ship, raised by the
/// `hull_delete` key or the panel's Delete button.
#[derive(Message, Clone, Copy, Debug)]
pub struct SectionDeleteCommand {
    /// The live section, a child of the player ship's root.
    pub target: Entity,
}

/// Why a delete is refused, in check order.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SectionDeleteRefusalType {
    /// The ship is not docked.
    NotDocked,
    /// The dock does not offer Refit.
    NoRefitService,
    /// The section is the port the dock holds by.
    DockedPort,
    /// The ship left would fail a post-build check it passed before.
    Build(RefitBuildFaultType),
    /// The parts weigh more than the hold has room for.
    Hold(HullStripPauseType),
}

/// How a delete is refused: the gate Remove wears, the words of its
/// tooltip, the parts the delete would give back and, for a split, the
/// sections that would be cut off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionDeleteRefusal {
    /// The gate of the panel's Remove.
    pub(crate) gate: VerbGate,
    /// The cause, as Remove's tooltip names it; empty while the gate hides
    /// Remove.
    pub(crate) reason: String,
    /// The parts the strip rule gives back at the section's health share,
    /// as an allowed delete would.
    pub(crate) parts: BTreeMap<ItemDesignId, u32>,
    /// The live sections that would lose the dock (those not in the piece
    /// holding the docked port); empty unless the reason is a split.
    pub(crate) severed: Vec<Entity>,
}

/// What a planned delete takes off and gives back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SectionDelete {
    /// The design section id.
    pub(crate) section: String,
    /// The parts the strip rule gives back.
    pub(crate) parts: BTreeMap<ItemDesignId, u32>,
}

impl ResolvedSite<'_> {
    /// Plan deleting live section `target` at health share `health_share`
    /// against the hold `own`; `None` when `target` is not a live section of
    /// this ship.
    pub(crate) fn plan_delete(
        &self,
        items: &GameItems,
        target: Entity,
        health_share: f32,
        own: &ShipInventory,
    ) -> Option<Result<SectionDelete, SectionDeleteRefusalType>> {
        let index = self.live.iter().position(|live| live.entity == target)?;
        let section = self.design.get(&self.live[index].id)?;
        Some(self.plan_delete_at(items, index, section, health_share, own))
    }

    fn plan_delete_at(
        &self,
        items: &GameItems,
        index: usize,
        section: &DesignSection,
        health_share: f32,
        own: &ShipInventory,
    ) -> Result<SectionDelete, SectionDeleteRefusalType> {
        match self.partner {
            None => return Err(SectionDeleteRefusalType::NotDocked),
            Some((_, false, _)) => return Err(SectionDeleteRefusalType::NoRefitService),
            Some((_, true, _)) => {}
        }
        if self.port == Some(self.live[index].entity) {
            return Err(SectionDeleteRefusalType::DockedPort);
        }
        if let Some(fault) = remove_build_fault(&self.placed(), index) {
            return Err(SectionDeleteRefusalType::Build(fault));
        }
        let target = StripTarget {
            recipe: &section.config.base.build,
            health_share,
        };
        let parts =
            plan_section_yield(items, target, own).map_err(SectionDeleteRefusalType::Hold)?;
        Ok(SectionDelete {
            section: section.id.clone(),
            parts,
        })
    }
}

/// The gate of the panel's Remove for `refusal`. Away from a dock that
/// refits Remove has no place: hidden. Every other cause disables it.
pub(crate) fn delete_gate(refusal: &SectionDeleteRefusalType) -> VerbGate {
    match refusal {
        SectionDeleteRefusalType::NotDocked | SectionDeleteRefusalType::NoRefitService => {
            VerbGate::Hidden
        }
        SectionDeleteRefusalType::DockedPort
        | SectionDeleteRefusalType::Build(_)
        | SectionDeleteRefusalType::Hold(_) => VerbGate::Disabled,
    }
}

/// The one word for an add that would leave the ship with the post-build
/// `fault`.
pub(crate) fn build_fault_tag(fault: &RefitBuildFaultType) -> &'static str {
    match fault {
        RefitBuildFaultType::Disconnected { .. } => "SPLITS",
        RefitBuildFaultType::InvalidSockets => "SOCKETS",
        RefitBuildFaultType::BlockedExit => "LANE",
        RefitBuildFaultType::Underpowered { .. } => "THRUST",
        RefitBuildFaultType::NoController => "NO CONTROLLER",
        RefitBuildFaultType::LastWeapon => "NO WPN",
        RefitBuildFaultType::Undercontrolled { .. } => "CTL COUNT",
    }
}

/// The live sections that would float off the dock once `live[index]` came
/// off and the ship fell into `pieces` (indices into the after-list): every
/// piece but the one holding the docked port.
///
/// # Panics
///
/// On fewer than two pieces, a piece index outside the live list, a section
/// in two pieces, or a port in no piece: the graph rule and the dock
/// disagree, which is a rule bug, not a runtime condition.
fn severed_sections(
    resolved: &ResolvedSite<'_>,
    index: usize,
    pieces: &[Vec<usize>],
) -> Vec<Entity> {
    assert!(
        pieces.len() >= 2,
        "delete: a split fault names {} piece(s)",
        pieces.len()
    );
    let port = resolved
        .port
        .expect("delete: a split is planned only while docked");
    let live_index = |after: usize| if after < index { after } else { after + 1 };
    let mut seen = vec![false; resolved.live.len()];
    let mut kept = None;
    for (piece_index, piece) in pieces.iter().enumerate() {
        for &after in piece {
            let at = live_index(after);
            let Some(section) = resolved.live.get(at) else {
                panic!(
                    "delete: piece index {after} is outside the {} live sections",
                    resolved.live.len()
                );
            };
            assert!(
                !std::mem::replace(&mut seen[at], true),
                "delete: live section {} is in two pieces",
                section.id
            );
            if section.entity == port {
                kept = Some(piece_index);
            }
        }
    }
    let kept = kept
        .unwrap_or_else(|| panic!("delete: the port {port:?} the dock holds by is in no piece"));
    pieces
        .iter()
        .enumerate()
        .filter(|(piece_index, _)| *piece_index != kept)
        .flat_map(|(_, piece)| {
            piece
                .iter()
                .map(|&after| resolved.live[live_index(after)].entity)
        })
        .collect()
}

/// The health share a delete gives parts back at: current over max, or
/// whole for a section with no pool.
fn health_share(health: Option<&Health>) -> f32 {
    match health {
        Some(health) if health.max > 0.0 => (health.current / health.max).clamp(0.0, 1.0),
        _ => 1.0,
    }
}

/// The parts a delete gives back, one line per part in id order: `+1 Frame`,
/// `+3 Panel`. Empty when it gives nothing back.
pub fn delete_yield_lines(items: &GameItems, parts: &BTreeMap<ItemDesignId, u32>) -> Vec<String> {
    parts
        .iter()
        .filter(|(_, count)| **count > 0)
        .map(|(item, count)| format!("+{count} {}", items.design(item).name))
        .collect()
}

/// What deleting live section `target` would do now: its design code and
/// the planned delete, or the [`SectionDeleteRefusal`]. `None` when `target`
/// is not a live section of this ship. The one rule the panel's Remove button
/// and [`apply_hull_delete_commands`] both read.
pub(crate) fn plan_hull_delete(
    resolved: &ResolvedSite<'_>,
    items: &GameItems,
    target: Entity,
    health: Option<&Health>,
    own: &ShipInventory,
) -> Option<(String, Result<SectionDelete, SectionDeleteRefusal>)> {
    let share = health_share(health);
    let planned = resolved.plan_delete(items, target, share, own)?;
    let index = resolved
        .live
        .iter()
        .position(|live| live.entity == target)?;
    let section = resolved.design.get(&resolved.live[index].id)?;
    let code = design_section_code(resolved.design, &section.id)?;
    let planned = planned.map_err(|refusal| {
        let severed = match &refusal {
            SectionDeleteRefusalType::Build(RefitBuildFaultType::Disconnected { pieces }) => {
                severed_sections(resolved, index, pieces)
            }
            _ => Vec::new(),
        };
        let reason = match &refusal {
            SectionDeleteRefusalType::NotDocked | SectionDeleteRefusalType::NoRefitService => {
                String::new()
            }
            SectionDeleteRefusalType::DockedPort => "Docked port".to_string(),
            SectionDeleteRefusalType::Build(fault) => match fault {
                RefitBuildFaultType::Disconnected { .. } => "Splits ship",
                RefitBuildFaultType::InvalidSockets => "Sockets",
                RefitBuildFaultType::BlockedExit => "Blocked lane",
                RefitBuildFaultType::Underpowered { .. } => "Thrust too low",
                RefitBuildFaultType::NoController => "Last controller",
                RefitBuildFaultType::LastWeapon => "Last weapon",
                RefitBuildFaultType::Undercontrolled { .. } => "Too few controllers",
            }
            .to_string(),
            SectionDeleteRefusalType::Hold(HullStripPauseType::HoldFull { need_g, free_g }) => {
                format!(
                    "Hold: {} free / {}",
                    kg_text(u64::from(*free_g)),
                    kg_text(*need_g)
                )
            }
        };
        let target = StripTarget {
            recipe: &section.config.base.build,
            health_share: share,
        };
        SectionDeleteRefusal {
            gate: delete_gate(&refusal),
            reason,
            parts: target.parts(),
            severed,
        }
    });
    Some((code, planned))
}

/// Raise a [`SectionDeleteCommand`] for the selection when the panel's
/// Delete button is clicked while the delete holds. A refused delete
/// disables or hides the button, so this is the backstop for a click in the
/// same frame the verdict turned.
pub(crate) fn on_hull_delete_button(
    _activate: On<Activate>,
    runtime: Res<HullRuntime>,
    mut deletes: MessageWriter<SectionDeleteCommand>,
) {
    let Some(target) = runtime.selected else {
        return;
    };
    if !matches!(runtime.delete_verdict(), Some(Ok(_))) {
        return;
    }
    deletes.write(SectionDeleteCommand { target });
}

/// Cache [`plan_hull_delete`] for the selection, for the panel's Remove
/// block, the Hull view's severed blocks, the `hull_delete` key and
/// [`HullRuntime::delete_verdict`]: the parts, or the refusal. `None` while
/// there is no selection, a part is in hand or the pane is closed: the block
/// hides and the key does nothing.
pub(crate) fn update_hull_delete_verdict(
    mut runtime: ResMut<HullRuntime>,
    held: Res<HeldPart>,
    items: Option<Res<GameItems>>,
    site: StationSite,
    q_health: Query<&Health, With<SectionMarker>>,
    q_hold: Query<&ShipInventory, With<PlayerSpaceshipMarker>>,
) {
    let verdict = (|| {
        let target = runtime.selected?;
        if !runtime.active || held.0.is_some() {
            return None;
        }
        let resolved = site.resolve(StationServiceType::Refit)?;
        let items = items.as_deref()?;
        let own = q_hold.get(resolved.player).ok()?;
        let (_, planned) =
            plan_hull_delete(&resolved, items, target, q_health.get(target).ok(), own)?;
        Some(planned.map(|delete| delete.parts))
    })();
    if runtime.delete_verdict != verdict {
        runtime.delete_verdict = verdict;
    }
}

/// Apply [`SectionDeleteCommand`]s by [`plan_hull_delete`]: put the parts in
/// the hold, queue one `Stripped` report with the player ship as the hull,
/// raise the [`SectionRemoveRequest`] and clear the selection; the hold and
/// the view show the result. A refused command changes nothing: the key and
/// the button refuse before they raise one. A command for a section no
/// longer live is dropped.
///
/// # Panics
///
/// On a player ship with no scenario id: every scenario ship wears one.
pub(crate) fn apply_hull_delete_commands(
    mut messages: MessageReader<SectionDeleteCommand>,
    mut runtime: ResMut<HullRuntime>,
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    site: StationSite,
    q_health: Query<&Health, With<SectionMarker>>,
    mut q_player: Query<
        (&EntityId, &mut ShipInventory, &mut ShipInventoryReports),
        With<PlayerSpaceshipMarker>,
    >,
) {
    if messages.is_empty() {
        return;
    }
    let (Some(resolved), Some(items)) = (site.resolve(StationServiceType::Refit), items) else {
        messages.clear();
        return;
    };
    // One delete a frame: the site was read before it, and the section it
    // took stays live until the commands run.
    let mut deleted = false;
    for command in messages.read() {
        if deleted {
            continue;
        }
        let Ok((hull, mut own, mut reports)) = q_player.get_mut(resolved.player) else {
            panic!(
                "delete: the player ship {:?} carries no scenario id or hold",
                resolved.player
            );
        };
        let Some((code, Ok(delete))) = plan_hull_delete(
            &resolved,
            &items,
            command.target,
            q_health.get(command.target).ok(),
            &own,
        ) else {
            continue;
        };
        for (item, &count) in &delete.parts {
            own.add(&items, item, count);
        }
        let lines = delete_yield_lines(&items, &delete.parts);
        info!(
            "delete: {code} ('{}') gave {}",
            delete.section,
            if lines.is_empty() {
                "nothing to salvage".to_string()
            } else {
                lines.join(", ")
            }
        );
        reports.0.push(ShipInventoryReport::Stripped {
            hull: hull.0.clone(),
            section: code.clone(),
            parts: delete.parts,
        });
        commands.trigger(SectionRemoveRequest {
            entity: resolved.player,
            section: command.target,
        });
        if runtime.selected == Some(command.target) {
            runtime.selected = None;
        }
        deleted = true;
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::test_items;

    use super::*;

    /// The sections `SectionRemoveRequest` asked to take off.
    #[derive(Resource, Default)]
    struct Removed(Vec<Entity>);

    fn cube_points() -> Vec<LinkPoint> {
        [
            ("px", Vec3::X),
            ("nx", Vec3::NEG_X),
            ("py", Vec3::Y),
            ("ny", Vec3::NEG_Y),
            ("pz", Vec3::Z),
            ("nz", Vec3::NEG_Z),
        ]
        .into_iter()
        .map(|(id, normal)| LinkPoint {
            id: id.to_string(),
            position: normal * 0.5,
            normal,
            skin: LinkPointSkinType::Clad,
        })
        .collect()
    }

    /// The player ship: a hull with its docking port above, its computer
    /// below, its drive aft and a gun forward, each a one-cell cube.
    struct Ship {
        player: Entity,
        port: Entity,
        hull: Entity,
        computer: Entity,
        drive: Entity,
        gun: Entity,
        /// A second gun on the hull's fore face, so one gun may come off.
        gun_b: Entity,
    }

    /// The delete app with the player ship holding `capacity_g`, docked port
    /// to port with a living station offering `services`.
    fn docked_app(capacity_g: u32, services: Vec<StationServiceType>) -> (App, Ship) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let items = test_items();
        app.insert_resource(items.clone());
        app.insert_resource(HullRuntime {
            active: true,
            ..default()
        });
        app.init_resource::<HeldPart>();
        nova_gameplay::test_support::show_every_interface_feature(&mut app);
        app.init_resource::<Removed>();
        app.add_message::<SectionDeleteCommand>();
        app.add_observer(
            |request: On<SectionRemoveRequest>, mut removed: ResMut<Removed>| {
                removed.0.push(request.section);
            },
        );
        app.add_systems(
            Update,
            (apply_hull_delete_commands, update_hull_delete_verdict).chain(),
        );
        let recipe = |circuits: u32, mechanisms: u32| {
            let mut parts = BTreeMap::from([("Circuit".into(), circuits)]);
            if mechanisms > 0 {
                parts.insert("Mechanism".into(), mechanisms);
            }
            BuildRecipe {
                credits: 10,
                parts,
                strip_yield: 0.5,
                strip_keep: None,
            }
        };
        let design =
            |id: &str, kind: SectionKind, position: Vec3, build: BuildRecipe| DesignSection {
                id: id.to_string(),
                position,
                rotation: Quat::IDENTITY,
                config: SectionConfig {
                    base: BaseSectionConfig {
                        id: id.to_string(),
                        name: id.to_string(),
                        collider: Some(SectionCollider::Cuboid { size: Vec3::ONE }),
                        link_points: cube_points(),
                        build,
                        ..default()
                    },
                    kind,
                },
            };
        let sections = vec![
            design(
                "hull",
                SectionKind::Hull(HullSectionConfig::default()),
                Vec3::ZERO,
                recipe(2, 0),
            ),
            design(
                "port",
                SectionKind::Docking(DockingSectionConfig::default()),
                Vec3::Y,
                recipe(2, 0),
            ),
            design(
                "computer",
                SectionKind::Controller(ControllerSectionConfig {
                    steering_lag: 0.2,
                    max_torque: 1.0,
                    render_mesh: None,
                    render_mesh_transform: None,
                }),
                Vec3::NEG_Y,
                recipe(2, 0),
            ),
            design(
                "drive",
                SectionKind::Thruster(ThrusterSectionConfig {
                    magnitude: 1000.0,
                    ..default()
                }),
                Vec3::NEG_X,
                recipe(2, 0),
            ),
            design(
                "gun",
                SectionKind::Turret(TurretSectionConfig::default()),
                Vec3::X,
                recipe(6, 2),
            ),
            design(
                "gun_b",
                SectionKind::Turret(TurretSectionConfig::default()),
                Vec3::Z,
                recipe(6, 2),
            ),
        ];
        let world = app.world_mut();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId("player".to_string()),
                ShipInventory::new(&items, capacity_g, []),
                ShipInventoryReports::default(),
                ShipDesignSections(sections.clone()),
            ))
            .id();
        let live: Vec<Entity> = sections
            .iter()
            .map(|section| {
                world
                    .spawn((
                        SectionMarker,
                        EntityId(section.id.clone()),
                        Transform::from_translation(section.position),
                        SectionLinkPoints(cube_points()),
                        Health::new(100.0),
                        ChildOf(player),
                    ))
                    .id()
            })
            .collect();
        let station = world
            .spawn((
                SpaceshipRootMarker,
                StationMarker,
                StationServices(services),
                StationBuilds(
                    sections
                        .iter()
                        .map(|section| section.config.base.id.clone())
                        .collect(),
                ),
            ))
            .id();
        let station_port = world.spawn(ChildOf(station)).id();
        let connection = world
            .spawn(DockingConnection {
                first_ship: player,
                first_section: live[1],
                second_ship: station,
                second_section: station_port,
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        world.entity_mut(player).insert(DockedShip {
            connection,
            helm: Quat::IDENTITY,
            drives: false,
        });
        app.update();
        (
            app,
            Ship {
                player,
                hull: live[0],
                port: live[1],
                computer: live[2],
                drive: live[3],
                gun: live[4],
                gun_b: live[5],
            },
        )
    }

    fn delete(app: &mut App, target: Entity) {
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(target);
        app.world_mut()
            .write_message(SectionDeleteCommand { target });
        app.update();
    }

    /// The cached verdict for `target` once it is selected.
    fn verdict(
        app: &mut App,
        target: Entity,
    ) -> Option<Result<BTreeMap<ItemDesignId, u32>, VerbGate>> {
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(target);
        app.update();
        app.world()
            .resource::<HullRuntime>()
            .delete_verdict()
            .map(|verdict| verdict.cloned().map_err(VerbGate::clone))
    }

    /// The cached refusal of `target` once it is selected.
    fn refusal(app: &mut App, target: Entity) -> SectionDeleteRefusal {
        verdict(app, target);
        match &app.world().resource::<HullRuntime>().delete_verdict {
            Some(Err(refusal)) => refusal.clone(),
            other => panic!("the delete is not refused: {other:?}"),
        }
    }

    /// The sections the cached verdict says would lose the dock, sorted.
    fn severed(app: &App) -> Vec<Entity> {
        let mut severed = app
            .world()
            .resource::<HullRuntime>()
            .delete_severed()
            .to_vec();
        severed.sort();
        severed
    }

    fn reports(app: &App, player: Entity) -> &[ShipInventoryReport] {
        &app.world()
            .get::<ShipInventoryReports>(player)
            .expect("the player keeps reports")
            .0
    }

    /// A part in hand takes Delete away: no verdict, so the button hides and
    /// the key and the button do nothing. An empty hand gives it back.
    #[test]
    fn a_part_in_hand_takes_delete_away() {
        let (mut app, ship) = docked_app(1_000_000, vec![StationServiceType::Refit]);
        app.insert_resource(HeldPart(Some("pdc".to_string())));
        assert_eq!(verdict(&mut app, ship.gun), None);
        app.insert_resource(HeldPart(None));
        assert!(matches!(verdict(&mut app, ship.gun), Some(Ok(_))));
    }

    /// A docked delete of a leaf gun names its strip yield before the press,
    /// puts it in the hold, reports it as stripped off the player's own hull,
    /// asks for its removal and clears the selection.
    #[test]
    fn a_deleted_section_puts_its_strip_yield_in_the_hold_and_reports_it_stripped() {
        let (mut app, ship) = docked_app(1_000_000, vec![StationServiceType::Refit]);
        app.world_mut().resource_mut::<HullRuntime>().selected = Some(ship.gun);
        app.update();
        assert_eq!(
            app.world().resource::<HullRuntime>().delete_verdict(),
            Some(Ok(&BTreeMap::from([
                ("Mechanism".into(), 1),
                ("Circuit".into(), 3)
            ])))
        );
        assert!(delete_yield_lines(&test_items(), &BTreeMap::new()).is_empty());

        delete(&mut app, ship.gun);
        let hold = app.world().get::<ShipInventory>(ship.player).unwrap();
        assert_eq!(hold.count(&"Circuit".into()), 3);
        assert_eq!(hold.count(&"Mechanism".into()), 1);
        let stripped: Vec<(&str, &str)> = reports(&app, ship.player)
            .iter()
            .filter_map(|report| match report {
                ShipInventoryReport::Stripped { hull, section, .. } => {
                    Some((hull.as_str(), section.as_str()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(stripped, [("player", "PDC-1")]);
        assert_eq!(app.world().resource::<Removed>().0, [ship.gun]);
        assert_eq!(app.world().resource::<HullRuntime>().selected(), None);
    }

    /// A docked port, a last weapon and a full hold each refuse a delete that
    /// still carries the parts an allowed delete of the same section gives at
    /// the same health.
    #[test]
    fn a_refused_delete_carries_the_parts_an_allowed_one_gives_at_the_same_health() {
        let (mut app, ship) = docked_app(1_000_000, vec![StationServiceType::Refit]);
        let damage = |app: &mut App, section: Entity| {
            app.world_mut().get_mut::<Health>(section).unwrap().current = 70.0;
        };
        damage(&mut app, ship.gun);
        let gun = BTreeMap::from([("Circuit".into(), 2)]);
        assert_eq!(
            verdict(&mut app, ship.gun),
            Some(Ok(gun.clone())),
            "7 tenths of a 6 circuit gun at a half yield"
        );

        app.world_mut()
            .entity_mut(ship.gun_b)
            .insert(SectionInactiveMarker);
        let last = refusal(&mut app, ship.gun);
        assert_eq!((last.reason.as_str(), &last.parts), ("Last weapon", &gun));

        // 20 kg of circuits, with room for 15.
        let (mut small, small_ship) = docked_app(15_000, vec![StationServiceType::Refit]);
        damage(&mut small, small_ship.gun);
        let full = refusal(&mut small, small_ship.gun);
        assert_eq!(
            (full.reason.as_str(), &full.parts),
            ("Hold: 15 kg free / 20 kg", &gun)
        );

        // The port comes off while the dock holds by another section.
        let connection = app
            .world()
            .get::<DockedShip>(ship.player)
            .unwrap()
            .connection;
        let hold_by = |app: &mut App, section: Entity| {
            app.world_mut()
                .get_mut::<DockingConnection>(connection)
                .unwrap()
                .first_section = section;
        };
        hold_by(&mut app, ship.gun_b);
        let port = BTreeMap::from([("Circuit".into(), 1)]);
        assert_eq!(verdict(&mut app, ship.port), Some(Ok(port.clone())));
        hold_by(&mut app, ship.port);
        let held = refusal(&mut app, ship.port);
        assert_eq!((held.reason.as_str(), &held.parts), ("Docked port", &port));
    }

    /// A delete that would split the ship, take its last working computer,
    /// its last working weapon or its last working drive, let go of the
    /// dock, overfill the hold or happen away from a refit is refused before
    /// any press: hidden away from a refit, else disabled with its cause as
    /// the tooltip words. A split names every section off the port's piece as
    /// severed. A command raised for it anyway changes nothing. A dead gun
    /// comes off while a working one stays.
    #[test]
    fn a_delete_is_refused_by_its_gate_and_changes_nothing() {
        let (mut app, ship) = docked_app(1_000_000, vec![StationServiceType::Refit]);
        let refused = |app: &mut App, target: Entity| {
            let refusal = refusal(app, target);
            assert_eq!(refusal.gate, VerbGate::Disabled);
            refusal.reason
        };
        assert_eq!(refused(&mut app, ship.hull), "Splits ship");
        // The hull joins everything: without it the port's piece is the port
        // alone, and the computer, the drive and the guns lose the dock.
        let mut cut = vec![ship.computer, ship.drive, ship.gun, ship.gun_b];
        cut.sort();
        assert_eq!(severed(&app), cut);
        assert_eq!(refused(&mut app, ship.computer), "Last controller");
        assert!(
            severed(&app).is_empty(),
            "only a split names severed sections"
        );
        assert_eq!(refused(&mut app, ship.drive), "Thrust too low");
        assert!(matches!(verdict(&mut app, ship.gun), Some(Ok(_))));
        app.world_mut()
            .entity_mut(ship.gun_b)
            .insert(SectionInactiveMarker);
        assert_eq!(
            refused(&mut app, ship.gun),
            "Last weapon",
            "a dead gun leaves the working one the last"
        );
        assert!(
            matches!(verdict(&mut app, ship.gun_b), Some(Ok(_))),
            "a dead gun comes off"
        );
        assert_eq!(refused(&mut app, ship.port), "Docked port");
        assert!(severed(&app).is_empty());
        delete(&mut app, ship.port);
        assert_eq!(
            app.world().resource::<HullRuntime>().selected(),
            Some(ship.port),
            "a refusal leaves its section selected"
        );

        // 30 kg of circuits and 40 kg of mechanism, with room for 50.
        let (mut small, small_ship) = docked_app(50_000, vec![StationServiceType::Refit]);
        assert_eq!(
            refused(&mut small, small_ship.gun),
            "Hold: 50 kg free / 70 kg"
        );
        delete(&mut small, small_ship.gun);

        let (mut storage, storage_ship) = docked_app(1_000_000, vec![StationServiceType::Storage]);
        assert_eq!(
            verdict(&mut storage, storage_ship.gun),
            Some(Err(VerbGate::Hidden))
        );
        delete(&mut storage, storage_ship.gun);

        for (app, player) in [
            (&app, ship.player),
            (&small, small_ship.player),
            (&storage, storage_ship.player),
        ] {
            assert!(reports(app, player).is_empty());
            assert!(app.world().resource::<Removed>().0.is_empty());
            assert!(
                app.world()
                    .get::<ShipInventory>(player)
                    .unwrap()
                    .count(&"Circuit".into())
                    == 0
            );
        }
    }
}
