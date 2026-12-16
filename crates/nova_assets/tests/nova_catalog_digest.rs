//! The catalog digest a save pins covers the effective linked `.nova`
//! gameplay, proved through the production `register_bundles` merge.

use std::path::Path;

use nova_assets::prelude::*;
use nova_lang::prelude::{format_nova, parse_nova};

#[path = "support/nova.rs"]
mod fixture;
use fixture::{load_catalog_and_merge, write_asset, write_base_and_frontier};

/// The digest of the base and frontier fixture after `edit` rewrites its
/// files, or `None` when the merge publishes no section packs.
fn digest_after(edit: impl FnOnce(&Path)) -> Option<ContentCatalogDigest> {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    edit(tmp.path());
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    app.world()
        .get_resource::<LoadedSectionPacks>()
        .map(|loaded| loaded.digest)
}

fn replace(root: &Path, rel: &str, from: &str, to: &str) {
    let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
    assert!(text.contains(from), "{rel} has no `{from}`");
    write_asset(root, rel, &text.replacen(from, to, 1));
}

fn unedited() -> ContentCatalogDigest {
    digest_after(|_| {}).expect("the fixture catalog has a digest")
}

#[test]
fn a_nova_gameplay_value_or_action_order_moves_the_catalog_digest() {
    let before = unedited();
    let price = digest_after(|root| {
        replace(
            root,
            "base/items.nova",
            "target_price_cr = 18",
            "target_price_cr = 19",
        );
    })
    .expect("a repriced catalog has a digest");
    assert_ne!(price, before, "an item price is gameplay");

    let reordered = digest_after(|root| {
        replace(
            root,
            "base/events.nova",
            "  consume_item(base/repair_kit, 1)\n  repair_section(target = most_damaged, amount = 40)",
            "  repair_section(target = most_damaged, amount = 40)\n  consume_item(base/repair_kit, 1)",
        );
    })
    .expect("a reordered catalog has a digest");
    assert_ne!(reordered, before, "a handler's action order is gameplay");
}

#[test]
fn nova_descriptions_comments_and_formatting_keep_the_catalog_digest() {
    let before = unedited();
    let presented = digest_after(|root| {
        replace(
            root,
            "base/items.nova",
            "Unrefined ferric asteroid rock.",
            "Raw iron rock.",
        );
        replace(
            root,
            "base/research.nova",
            "Alloy steel plates for heavy ship construction.",
            "Heavy plate.",
        );
        replace(
            root,
            "mods/frontier/frontier.nova",
            "Electrostatic propellant core.",
            "A core.",
        );
    })
    .expect("a redescribed catalog has a digest");
    assert_eq!(presented, before, "a description is presentation");

    let reformatted = digest_after(|root| {
        for rel in [
            "base/consts.nova",
            "base/items.nova",
            "base/sections.nova",
            "base/recipes.nova",
            "base/research.nova",
            "base/events.nova",
            "base/world.nova",
            "mods/frontier/frontier.nova",
        ] {
            let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
            let formatted = format_nova(&parse_nova(&text).expect("the fixture parses"));
            assert_ne!(formatted, text, "{rel} is already in canonical form");
            write_asset(
                root,
                rel,
                &format!("// a comment\n\n/* and a block */\n{formatted}\n\n"),
            );
        }
    })
    .expect("a reformatted catalog has a digest");
    assert_eq!(reformatted, before, "formatting and comments are source");
}

const IRON_ORE_OVERLAY: &str = r#"
item base/iron_ore {
  name = "Iron Ore"
  description = "Frontier ore."
  category = material
  mass_g = 600
  target_price_cr = 18
}
"#;

#[test]
fn only_the_effective_nova_declaration_moves_the_catalog_digest() {
    let overlay = |root: &Path, overlay_mass: &str| {
        let rel = "mods/frontier/frontier.nova";
        let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
        write_asset(
            root,
            rel,
            &format!(
                "{text}{}",
                IRON_ORE_OVERLAY.replace("mass_g = 600", overlay_mass)
            ),
        );
    };
    let overlaid = digest_after(|root| overlay(root, "mass_g = 600"))
        .expect("an overlaid catalog has a digest");
    assert_ne!(overlaid, unedited(), "the overlay is the effective ore");

    let shadowed = digest_after(|root| {
        overlay(root, "mass_g = 600");
        replace(root, "base/items.nova", "mass_g = 500", "mass_g = 777");
    })
    .expect("an overlaid catalog has a digest");
    assert_eq!(
        shadowed, overlaid,
        "the base ore the overlay replaces is not played"
    );

    let moved = digest_after(|root| overlay(root, "mass_g = 601"))
        .expect("an overlaid catalog has a digest");
    assert_ne!(moved, overlaid, "the overlay ore is played");
}

#[test]
fn a_base_nova_world_that_does_not_compile_publishes_no_catalog_digest() {
    let broken = digest_after(|root| {
        replace(root, "base/items.nova", "mass_g = 500", "mass_g = 0");
    });
    assert_eq!(
        broken, None,
        "no save may pin a catalog that did not compile"
    );
}

#[test]
fn a_mod_whose_nova_does_not_compile_is_refused_and_the_digest_covers_the_rest() {
    let broken = digest_after(|root| {
        replace(
            root,
            "mods/frontier/frontier.nova",
            "item = base/steel",
            "item = base/no_such_item",
        );
    })
    .expect("the base still publishes a digest");
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    let base_only = load_catalog_and_merge(tmp.path(), &["base"])
        .world()
        .resource::<LoadedSectionPacks>()
        .digest;
    assert_eq!(broken, base_only, "the refused mod plays no part");
}

/// Append to the frontier mod an exact copy of the base declaration that
/// starts with `header`.
fn redeclare_in_frontier(root: &Path, base_rel: &str, header: &str) {
    let base = std::fs::read_to_string(root.join(base_rel)).expect("read fixture file");
    let start = base.find(header).expect("the base declares it");
    let end = start + base[start..].find("\n}\n").expect("the declaration ends") + 3;
    let rel = "mods/frontier/frontier.nova";
    let text = std::fs::read_to_string(root.join(rel)).expect("read fixture file");
    write_asset(root, rel, &format!("{text}\n{}", &base[start..end]));
}

#[test]
fn a_nova_section_credited_to_another_mod_moves_the_catalog_digest() {
    let before = unedited();
    let item =
        digest_after(|root| redeclare_in_frontier(root, "base/items.nova", "item base/carbon {"))
            .expect("a redeclared catalog has a digest");
    assert_eq!(
        item, before,
        "an identical item overlay plays the same item"
    );

    let section = digest_after(|root| {
        redeclare_in_frontier(root, "base/sections.nova", "section base/hull {")
    })
    .expect("a redeclared catalog has a digest");
    assert_ne!(
        section, before,
        "generated ships prefer parts from one pack, so a section's mod is played"
    );
}
