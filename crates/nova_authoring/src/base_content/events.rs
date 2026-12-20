//! Built-in global event handlers: the base game's top-level `on <Event>`
//! rules. `content gen` writes them into `assets/base/events/base.nova`.

use nova_lang::{
    ast::{CallArg, CallArgValue, CallExpr, EventHandler},
    lexer::Span,
};

fn call(name: &str, args: Vec<(&str, CallArgValue)>) -> CallExpr {
    CallExpr {
        name: name.to_string(),
        args: args
            .into_iter()
            .map(|(name, value)| CallArg {
                name: Some(name.to_string()),
                value,
            })
            .collect(),
        span: Span::default(),
    }
}

/// The base game's global handlers, in file order.
///
/// A destroyed ship drops its hold as a canister. The engine runs this form
/// itself (`ActiveEngineRules::ejects_ship_cargo_on_destroy`); without it a
/// destroyed ship drops no hold.
pub(crate) fn global_handlers() -> Vec<EventHandler> {
    vec![EventHandler {
        event: "OnDestroyed".to_string(),
        once: None,
        label: None,
        at: None,
        filters: vec![call(
            "entity",
            vec![("type", CallArgValue::Ident("ship".to_string()))],
        )],
        actions: vec![call(
            "spawn_canister",
            vec![("cargo", CallArgValue::Ident("entity.cargo".to_string()))],
        )],
        span: Span::default(),
    }]
}
