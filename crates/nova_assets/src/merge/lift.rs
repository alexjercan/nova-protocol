//! Lifts runtime designs back into `.nova` declarations.
//!
//! The projection (`super::nova`) turns compiled `.nova` declarations into
//! runtime designs. This module is its inverse for the authoring tools: the
//! base content builders and the editor hold runtime designs and write them
//! as `.nova` source. A lift keeps only what a declaration authors; derived
//! values (an anchor price) are not lifted.

use nova_gameplay::prelude::{ItemCategoryType, ItemDesign};
use nova_lang::{
    ast::{self, Decl, ItemDecl, NovaFile, SlashId},
    lexer::Span,
};
use nova_modding::prelude::Content;

/// The `.nova` category of a runtime item category.
pub fn nova_item_category(category: ItemCategoryType) -> ast::ItemCategoryType {
    match category {
        ItemCategoryType::Raw => ast::ItemCategoryType::Raw,
        ItemCategoryType::Material => ast::ItemCategoryType::Material,
        ItemCategoryType::Repair => ast::ItemCategoryType::Repair,
        ItemCategoryType::Ammo => ast::ItemCategoryType::Ammo,
        ItemCategoryType::Medical => ast::ItemCategoryType::Medical,
        ItemCategoryType::Food => ast::ItemCategoryType::Food,
        ItemCategoryType::Parts => ast::ItemCategoryType::Parts,
        ItemCategoryType::Contraband => ast::ItemCategoryType::Contraband,
    }
}

/// The `.nova` declaration of an item design. The design's
/// `target_price_cr` is written as authored.
pub fn nova_item_decl(item: &ItemDesign) -> ItemDecl {
    ItemDecl {
        id: SlashId::new(item.id.as_str()),
        name: item.name.clone(),
        description: item.about.clone(),
        category: nova_item_category(item.category),
        mass_g: u64::from(item.mass_g),
        target_price_cr: item.target_price_cr.map(u64::from),
        span: Span::default(),
    }
}

/// The item design a `.nova` declaration authors, with its authored price
/// only. The load fills a derived anchor price; an editor must not.
pub fn authored_item_design(decl: &ItemDecl) -> ItemDesign {
    super::nova_item_design(decl, &Default::default())
}

/// A `.nova` file as an authoring tool holds it: the declarations it edits as
/// content, and every other declaration, kept as parsed.
#[derive(Clone, Debug, Default)]
pub struct LiftedNovaFile {
    /// The lifted declarations, in file order.
    pub content: Vec<Content>,
    /// The declarations no lift covers yet, in file order.
    pub kept: Vec<Decl>,
}

/// Splits `file` into what an authoring tool edits and what it keeps. The
/// `mod` header is dropped: the package that loads the file names it.
pub fn lift_nova_file(file: &NovaFile) -> LiftedNovaFile {
    let mut lifted = LiftedNovaFile::default();
    for decl in &file.decls {
        match decl {
            Decl::Item(item) => lifted
                .content
                .push(Content::Item(authored_item_design(item))),
            other => lifted.kept.push(other.clone()),
        }
    }
    lifted
}

/// The `.nova` file of `content`, then `kept`, with no `mod` header. Fails on
/// the first content kind `.nova` does not declare.
pub fn lower_nova_file<'a>(
    content: impl IntoIterator<Item = &'a Content>,
    kept: &[Decl],
) -> Result<NovaFile, String> {
    let mut decls = Vec::new();
    for item in content {
        match item {
            Content::Item(design) => decls.push(Decl::Item(nova_item_decl(design))),
            other => {
                return Err(format!(
                    "{} '{}' cannot be written to a .nova file",
                    other.kind(),
                    other.id()
                ))
            }
        }
    }
    decls.extend(kept.iter().cloned());
    Ok(NovaFile {
        mod_header: None,
        decls,
    })
}
