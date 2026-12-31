//! The Hull panel's Placing block: while a part is in hand ([`HeldPart`]),
//! the panel shows that part in place of the selection. The block names the
//! part under its family icon, gives its price (the credits, the parts from
//! the hold and the parts the station sells into it), the socket it mates by
//! and its roll. A part the ship cannot pay for shows the price, or `PARTS`,
//! in Danger. When the hand empties, the selection comes back.
//!
//! Touch this module when changing what the panel shows for a part in hand.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{metrics, preview_frame, spawn_block, spawn_kv, text, TextRole},
    theme::UiColorType,
    widget::{ThemedImageTint, ThemedText},
};

use super::{
    ghost::HullPlacementPreview,
    rebuild::{StationSite, StationSiteType},
    refit::payment_refusal_tag,
    scene::HullRuntime,
    sections::{HullSubjectType, HullViewSubject},
};
use crate::icons::{icon_node, InterfaceIcons, SectionIconType};

/// The `Name` of the Placing block, for driven runs.
pub const HULL_HELD_PANEL: &str = "HullHeldPanel";

/// The panel's selection content, hidden while a part is in hand.
#[derive(Component)]
pub(crate) struct HullSelectionBlock;

/// The panel's Placing block, shown while a part is in hand.
#[derive(Component)]
pub(crate) struct HullHeldBlock;

/// The part in hand's family icon in the Placing block.
#[derive(Component)]
pub(crate) struct HullHeldIcon;

/// Which value of the part in hand a Placing block text shows.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HullHeldField {
    /// The part's name.
    Name,
    /// The credits, or why the part cannot be paid.
    Price,
    /// The parts the hold gives.
    FromHold,
    /// The parts the station sells into it.
    Bought,
    /// The socket the part mates by, of its sockets.
    Socket,
    /// The roll about the mating axis.
    Roll,
}

/// Build the Placing block, hidden until a part is in hand:
/// [`update_hull_held_block`] fills it.
pub(crate) fn spawn_hull_held_block(panel: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    let mut block = spawn_block(
        panel,
        "Placing",
        (HullHeldBlock, Name::new(HULL_HELD_PANEL)),
    );
    block.entry::<Node>().and_modify(|mut node| {
        node.display = Display::None;
        // The first block of the panel: a rule above it would stand loose
        // under the panel's own border.
        node.border.top = Val::ZERO;
        node.padding.top = Val::ZERO;
    });
    block.with_children(|block| {
        block.spawn(preview_frame()).with_children(|frame| {
            frame.spawn((
                HullHeldIcon,
                icon_node(
                    icons.section(SectionIconType::Hull),
                    SectionIconType::Hull.color(),
                    metrics::PREVIEW * 0.75,
                ),
            ));
        });
        block.spawn((HullHeldField::Name, text("", TextRole::Title)));
        for (label, field) in [
            ("Price", HullHeldField::Price),
            ("Owned parts", HullHeldField::FromHold),
            ("Bought", HullHeldField::Bought),
            ("Socket", HullHeldField::Socket),
            ("Roll", HullHeldField::Roll),
        ] {
            spawn_kv(block, label, (field, text("", TextRole::Value)));
        }
    });
}

/// Show the Placing block in place of the selection while a part is in hand
/// on the player's own ship, and fill it: the part, its price at the docked
/// station, and the socket and roll of [`HullRuntime::mount`]. The price is
/// the aimed placement's when the ghost stands valid, else the part's section
/// recipe, the price the catalogue gives.
#[expect(
    clippy::too_many_arguments,
    reason = "one block read from the hand, the mount, the site and the holds"
)]
pub(crate) fn update_hull_held_block(
    held: Res<HeldPart>,
    runtime: Res<HullRuntime>,
    subject: Res<HullViewSubject>,
    preview: Res<HullPlacementPreview>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    sections: Option<Res<GameSections>>,
    icons: Res<InterfaceIcons>,
    site: StationSite,
    q_holds: Query<(&ShipInventory, &ShipCredits)>,
    q_storage: Query<&StationStorage, With<StationMarker>>,
    mut q_block: Query<
        (&mut Node, Has<HullHeldBlock>),
        Or<(With<HullHeldBlock>, With<HullSelectionBlock>)>,
    >,
    mut q_text: Query<(&HullHeldField, &mut Text, &mut ThemedText)>,
    mut q_icon: Query<(&mut ImageNode, &mut ThemedImageTint), With<HullHeldIcon>>,
) {
    let offered = held
        .0
        .as_ref()
        .filter(|_| runtime.active && subject.0 == HullSubjectType::Player)
        .zip(sections.as_ref())
        .map(|(prototype, sections)| {
            sections.get_section(prototype).unwrap_or_else(|| {
                panic!("held part: the section catalogue has no part '{prototype}'")
            })
        });
    for (mut node, is_held) in &mut q_block {
        let display = if offered.is_some() == is_held {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(offered) = offered else {
        return;
    };

    let aimed = preview
        .placement
        .as_ref()
        .filter(|placement| placement.prototype == offered.base.id)
        .and_then(|placement| placement.payment.clone());
    let payment = aimed.map(Ok).or_else(|| {
        let items = items.as_ref()?;
        let resolved = site.resolve(StationSiteType::Refit)?;
        let (own, own_cr) = q_holds.get(resolved.player).ok()?;
        let (stock, stock_cr) = resolved.site_stock(|site| {
            q_holds
                .get(site)
                .ok()
                .map(|(stock, credits)| (stock, credits.0))
        })?;
        Some(plan_place_payment(
            items,
            &recipes.as_deref()?.section_recipe(&offered.base.id)?.inputs,
            (stock, stock_cr),
            (own, own_cr.0),
            resolved.owned,
            resolved.partner.and_then(|(at, ..)| q_storage.get(at).ok()),
            resolved.price_multiplier,
        ))
    });
    let parts = |count: u32| {
        if count == 1 {
            "1 part".to_string()
        } else {
            format!("{count} parts")
        }
    };
    let (price, from_hold, bought, price_color) = match &payment {
        Some(Ok(payment)) => (
            cr_text(payment.price_cr),
            parts(
                payment
                    .from_hold
                    .values()
                    .chain(payment.from_storage.values())
                    .chain(payment.from_station.values())
                    .sum(),
            ),
            parts(payment.bought.values().sum()),
            UiColorType::Text,
        ),
        Some(Err(refusal)) => (
            payment_refusal_tag(refusal),
            "-".to_string(),
            "-".to_string(),
            UiColorType::Danger,
        ),
        None => (
            "-".to_string(),
            "-".to_string(),
            "-".to_string(),
            UiColorType::Danger,
        ),
    };
    let sockets = offered.base.link_points.len();
    let socket = if sockets == 0 {
        "none".to_string()
    } else {
        format!("{} of {sockets}", runtime.mount.source % sockets + 1)
    };
    let roll = format!("{} deg", runtime.mount.roll % 4 * 90);

    for (field, mut text, mut themed) in &mut q_text {
        let (value, color) = match field {
            HullHeldField::Name => (&offered.base.name, UiColorType::Text),
            HullHeldField::Price => (&price, price_color),
            HullHeldField::FromHold => (&from_hold, UiColorType::Text),
            HullHeldField::Bought => (&bought, UiColorType::Text),
            HullHeldField::Socket => (&socket, UiColorType::Text),
            HullHeldField::Roll => (&roll, UiColorType::Text),
        };
        if text.0 != *value {
            text.0 = value.clone();
        }
        if themed.color != color {
            themed.color = color;
        }
    }
    let icon = SectionIconType::of(offered.kind.class());
    for (mut image, mut tint) in &mut q_icon {
        let wanted = icons.section(icon);
        if image.image != wanted {
            image.image = wanted;
        }
        if tint.color != icon.color() {
            tint.color = icon.color();
        }
    }
}
