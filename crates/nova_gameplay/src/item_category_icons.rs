//! Item category masks shared by the interface panes and the HUD.

use bevy::prelude::*;
use nova_ui::icon_mask::prelude::*;

use crate::prelude::ItemCategoryType;

/// Shared item category masks. Clones reference the same image assets.
#[derive(Resource, Clone)]
pub struct ItemCategoryIcons([Handle<Image>; ITEM_CATEGORIES.len()]);

impl ItemCategoryIcons {
    /// Draw one mask for each category into the image store.
    pub fn new(images: &mut Assets<Image>) -> Self {
        Self(
            ITEM_CATEGORIES
                .map(|category| icon_mask(images, |p, px| category_coverage(category, p, px))),
        )
    }

    /// The mask for `category`, ready to tint with its theme tone.
    pub fn icon(&self, category: ItemCategoryType) -> Handle<Image> {
        self.0[category as usize].clone()
    }
}

impl FromWorld for ItemCategoryIcons {
    fn from_world(world: &mut World) -> Self {
        Self::new(&mut world.resource_mut::<Assets<Image>>())
    }
}

/// Every item category, in declaration order, which is the order its mask is
/// stored in: [`ItemCategoryIcons::icon`] indexes by `category as usize`.
const ITEM_CATEGORIES: [ItemCategoryType; 9] = [
    ItemCategoryType::Raw,
    ItemCategoryType::Material,
    ItemCategoryType::Repair,
    ItemCategoryType::Ammo,
    ItemCategoryType::Medical,
    ItemCategoryType::Food,
    ItemCategoryType::Parts,
    ItemCategoryType::Contraband,
    ItemCategoryType::Research,
];

// A category listed out of declaration order would draw another category's
// mask, so the build fails instead.
const _: () = {
    let mut index = 0;
    while index < ITEM_CATEGORIES.len() {
        assert!(
            ITEM_CATEGORIES[index] as usize == index,
            "ITEM_CATEGORIES must list ItemCategoryType in declaration order"
        );
        index += 1;
    }
};

/// A pile of lumps for raw goods, an ingot for refined material, a wrench
/// for repair stock, three rounds for ammo, a tin for food, a gear for parts
/// and a struck-through crate for contraband.
fn category_coverage(category: ItemCategoryType, p: Vec2, px: f32) -> f32 {
    match category {
        ItemCategoryType::Raw => {
            let lumps = circle(p, Vec2::new(-0.4, 0.4), 0.36)
                .min(circle(p, Vec2::new(0.4, 0.42), 0.34))
                .min(circle(p, Vec2::new(0.0, -0.2), 0.4));
            solid(lumps, px)
        }
        ItemCategoryType::Material => {
            // A cast ingot side on: a trapezoid wider at its foot, its top
            // face a lighter band.
            let ingot = polygon(
                p,
                &[
                    Vec2::new(-0.55, -0.35),
                    Vec2::new(0.55, -0.35),
                    Vec2::new(0.85, 0.55),
                    Vec2::new(-0.85, 0.55),
                ],
            );
            let top = segment(p, Vec2::new(-0.5, -0.35), Vec2::new(0.5, -0.35), 0.12);
            (solid(ingot, px) * 0.7)
                .max(solid(ingot.abs() - 0.06, px))
                .max(solid(top, px))
        }
        ItemCategoryType::Repair | ItemCategoryType::Medical => {
            let head = ring(p, Vec2::new(-0.35, -0.35), 0.3, 0.2);
            // The jaw: the head's ring opens toward the top left.
            let jaw = circle(p, Vec2::new(-0.62, -0.62), 0.22);
            let handle = segment(p, Vec2::new(-0.15, -0.15), Vec2::new(0.7, 0.7), 0.24);
            solid(head.max(-jaw).min(handle), px)
        }
        ItemCategoryType::Ammo => [-0.5f32, 0.0, 0.5]
            .into_iter()
            .map(|x| {
                let case = polygon(
                    p,
                    &[
                        Vec2::new(x - 0.16, -0.2),
                        Vec2::new(x + 0.16, -0.2),
                        Vec2::new(x + 0.16, 0.85),
                        Vec2::new(x - 0.16, 0.85),
                    ],
                );
                let tip = circle(p, Vec2::new(x, -0.3), 0.16).max(p.y - (-0.2));
                let nose = polygon(
                    p,
                    &[
                        Vec2::new(x, -0.85),
                        Vec2::new(x + 0.16, -0.3),
                        Vec2::new(x - 0.16, -0.3),
                    ],
                );
                solid(case.min(tip).min(nose), px)
            })
            .fold(0.0, f32::max),
        ItemCategoryType::Food => {
            let tin = polygon(
                p,
                &[
                    Vec2::new(-0.6, -0.55),
                    Vec2::new(0.6, -0.55),
                    Vec2::new(0.6, 0.75),
                    Vec2::new(-0.6, 0.75),
                ],
            );
            let lid = segment(p, Vec2::new(-0.72, -0.72), Vec2::new(0.72, -0.72), 0.14);
            let band = segment(p, Vec2::new(-0.6, 0.1), Vec2::new(0.6, 0.1), 0.1);
            (solid(tin, px) * 0.55)
                .max(solid(tin.abs() - 0.06, px))
                .max(solid(lid, px))
                .max(solid(band, px))
        }
        ItemCategoryType::Parts => {
            let teeth = (0..8)
                .map(|tooth| {
                    let axis = Vec2::from_angle(std::f32::consts::FRAC_PI_4 * tooth as f32);
                    segment(p, axis * 0.5, axis * 0.88, 0.22)
                })
                .fold(f32::INFINITY, f32::min);
            let wheel = ring(p, Vec2::ZERO, 0.42, 0.26);
            solid(wheel.min(teeth), px)
        }
        ItemCategoryType::Contraband => {
            // The food tin's box with no lid or band, outlined, under a bar
            // from corner to corner.
            let crate_box = polygon(
                p,
                &[
                    Vec2::new(-0.6, -0.6),
                    Vec2::new(0.6, -0.6),
                    Vec2::new(0.6, 0.6),
                    Vec2::new(-0.6, 0.6),
                ],
            );
            let strike = segment(p, Vec2::new(-0.85, 0.85), Vec2::new(0.85, -0.85), 0.2);
            (solid(crate_box, px) * 0.35)
                .max(solid(crate_box.abs() - 0.06, px))
                .max(solid(strike, px))
        }
        ItemCategoryType::Research => {
            // A flask: a narrow neck over a wide foot, outlined, with the
            // lower half filled. Two convex parts, since `polygon` takes
            // only convex outlines.
            let neck = polygon(
                p,
                &[
                    Vec2::new(-0.2, -0.8),
                    Vec2::new(0.2, -0.8),
                    Vec2::new(0.2, -0.2),
                    Vec2::new(-0.2, -0.2),
                ],
            );
            let body = polygon(
                p,
                &[
                    Vec2::new(-0.2, -0.25),
                    Vec2::new(0.2, -0.25),
                    Vec2::new(0.7, 0.75),
                    Vec2::new(-0.7, 0.75),
                ],
            );
            let flask = neck.min(body);
            let lip = segment(p, Vec2::new(-0.36, -0.8), Vec2::new(0.36, -0.8), 0.12);
            (solid(body.max(0.2 - p.y), px) * 0.55)
                .max(solid(flask.abs() - 0.06, px))
                .max(solid(lip, px))
        }
    }
}
