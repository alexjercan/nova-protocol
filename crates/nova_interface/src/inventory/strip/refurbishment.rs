//! The refurbishment alternative in the Inventory wreck block.

use nova_world_base::prelude::{press_refurbishment, refurbishment_quote, RefurbishmentQuote};

use super::*;

/// The action that starts unpaid refurbishment of the dock partner.
pub const INVENTORY_REFURBISH_BUTTON: &str = "InventoryRefurbishButton";
/// The refurbishment meter's time text.
pub const INVENTORY_REFURBISH_PROGRESS: &str = "InventoryRefurbishProgress";

#[derive(Resource, Default)]
pub(crate) struct RefurbishmentRead(Option<RefurbishmentQuote>);

#[derive(Component)]
pub(crate) struct RefurbishmentCell;

#[derive(Component)]
pub(crate) struct RefurbishmentButton {
    cancel: bool,
}

#[derive(Component, Default)]
pub(crate) struct Ingredients(Vec<(ItemDesignId, String, UiColorType)>);

pub(super) fn spawn_refurbishment(block: &mut ChildSpawnerCommands) {
    block.spawn((
        RefurbishmentCell,
        Node {
            height: Val::Px(1.0),
            grid_column: GridPlacement::span(4),
            display: Display::None,
            ..default()
        },
        BackgroundColor(Color::NONE),
        ThemedFill::alpha(UiColorType::Accent, 0.3),
    ));
    block
        .spawn((
            RefurbishmentCell,
            Node {
                display: Display::None,
                ..action_slot()
            },
        ))
        .with_children(|slot| {
            for (cancel, label, name) in [
                (false, "Refurbish", INVENTORY_REFURBISH_BUTTON),
                (true, "Cancel", "InventoryRefurbishCancel"),
            ] {
                let spec = ButtonSpec::control(label);
                slot.spawn((
                    RefurbishmentButton { cancel },
                    Name::new(name),
                    button(if cancel { spec } else { spec.primary() }),
                    VerbGate::Hidden,
                    ButtonCueType::Owned,
                ))
                .observe(press);
            }
        });
    let [label, track, figure] = spawn_meter_cells(
        block,
        "Total",
        StripBlockFill::Refurbishment,
        StripBlockField::Refurbishment,
    );
    for id in [label, track, figure] {
        block
            .commands()
            .entity(id)
            .insert(RefurbishmentCell)
            .queue(|mut cell: EntityWorldMut| {
                cell.get_mut::<Node>().expect("meter cell").display = Display::None;
            });
    }
    block
        .commands()
        .entity(figure)
        .insert(Name::new(INVENTORY_REFURBISH_PROGRESS));
    // Like the Strip yield tiles: two empty cells, then tiles under the bar.
    block.spawn((
        RefurbishmentCell,
        Node {
            display: Display::None,
            ..default()
        },
    ));
    block.spawn((
        RefurbishmentCell,
        Node {
            display: Display::None,
            ..default()
        },
    ));
    block.spawn((
        RefurbishmentCell,
        Ingredients::default(),
        Node {
            grid_column: GridPlacement::span(2),
            display: Display::None,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(metrics::GAP_L),
            row_gap: Val::Px(metrics::GAP_S),
            min_width: Val::Px(0.0),
            ..default()
        },
    ));
}

fn press(_: On<Activate>, site: StripSite, mut commands: Commands) {
    if let Some(player) = site.player().filter(|_| site.offers_work()) {
        commands.queue(move |world: &mut World| press_refurbishment(world, player));
    }
}

pub(crate) fn read_refurbishment(world: &mut World) {
    let quote = if InterfaceFeatures::shown(
        world.get_resource::<InterfaceFeatures>(),
        InterfaceFeatureType::Strip,
    ) && world
        .get_resource::<State<nova_gameplay::prelude::PauseStates>>()
        .is_none_or(|state| *state.get() == nova_gameplay::prelude::PauseStates::Interface)
    {
        let player = world
            .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .single(world)
            .ok();
        player.and_then(|payer| refurbishment_quote(world, payer))
    } else {
        None
    };
    world.resource_mut::<RefurbishmentRead>().0 = quote;
}

#[expect(
    clippy::too_many_arguments,
    reason = "the wreck card updates its cells, verbs, meter and ingredient tiles"
)]
pub(crate) fn update_refurbishment(
    read: Res<RefurbishmentRead>,
    items: Res<GameItems>,
    icons: Res<InterfaceIcons>,
    mut cells: Query<&mut Node, (With<RefurbishmentCell>, Without<StripBlockFill>)>,
    mut fields: Query<(&StripBlockField, &mut Text)>,
    mut fills: Query<(&StripBlockFill, &mut Node), Without<RefurbishmentCell>>,
    mut buttons: Query<(&RefurbishmentButton, &mut VerbGate)>,
    mut rows: Query<(Entity, &mut Ingredients)>,
    mut commands: Commands,
) {
    let quote = read.0.as_ref();
    let working = quote.and_then(|q| q.remaining);
    for node in &mut cells {
        let display = if quote.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        node.map_unchanged(|node| &mut node.display)
            .set_if_neq(display);
    }
    for (button, mut gate) in &mut buttons {
        gate.set_if_neq(match (quote, button.cancel, working) {
            (Some(_), true, Some(_)) => VerbGate::Ready,
            (Some(q), false, None) if q.fleet_full => {
                VerbGate::Tagged(crate::deals::FLEET_FULL_TAG)
            }
            (Some(q), false, None) if !q.stripping && q.affordable() => VerbGate::Ready,
            (Some(_), false, None) => VerbGate::Disabled,
            _ => VerbGate::Hidden,
        });
    }
    let Some(quote) = quote else {
        return;
    };
    let duration = quote.seconds;
    let line = match working {
        Some(left) => format!("{} left", duration_text(left as f32)),
        None => format!("{} total", duration_text(duration as f32)),
    };
    for (field, mut text) in &mut fields {
        if *field == StripBlockField::Refurbishment && text.0 != line {
            text.0.clone_from(&line);
        }
    }
    for (fill, node) in &mut fills {
        if *fill == StripBlockFill::Refurbishment {
            node.map_unchanged(|node| &mut node.width)
                .set_if_neq(Val::Percent(
                    100.0 * (1.0 - working.unwrap_or(duration) / duration) as f32,
                ));
        }
    }
    let parts: Vec<_> = quote
        .fit
        .parts
        .iter()
        .map(|(item, &count)| {
            let have = quote.hold.count(item);
            let (count, tone) = if have < count {
                (format!("{have}/{count}"), UiColorType::Danger)
            } else {
                (count.to_string(), UiColorType::Text)
            };
            (item.clone(), count, tone)
        })
        .collect();
    for (entity, mut drawn) in &mut rows {
        if drawn.0 == parts {
            continue;
        }
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .with_children(|row| {
                for (item, count, tone) in &parts {
                    spawn_part_tile(row, &icons, &items, item, count, *tone);
                }
            });
        drawn.0.clone_from(&parts);
    }
}
