//! The `.nova` public modding language: lexer, parser, AST, expression
//! evaluator, semantic linker/validator, and derived world indexes.
//!
//! Engine-free by design so offline tools, mod portals, tests, and the game
//! runtime all share one exact grammar and validation contract.

#![warn(missing_docs)]

pub mod ast;
pub mod compile;
pub mod expr;
pub mod format;
pub mod gameplay;
pub mod lexer;
pub mod parser;
#[cfg(feature = "serde")]
pub mod value;

/// Glob-import surface for `.nova` parsing, formatting, expression evaluation, and compilation.
pub mod prelude {
    pub use crate::{
        ast::*,
        compile::{
            compile_world, global_handler_runner, hp_fraction_comparison, quote_price_with_consts,
            CompileError, CompiledWorld, DeclarationSource, DeclarationType, ExternalDeclaration,
            GlobalHandlerRunnerType, ModPackage, PriceQuote, ResearchBand, UnlockerSource,
        },
        expr::{collect_vars, eval_expr, eval_predicate, eval_value, EvalError, ExprValue},
        format::{format_decl, format_expr, format_nova},
        gameplay::CompiledGameplay,
        lexer::{tokenize, LexError, Span, Token, TokenKind},
        parser::{parse_nova, ParseError},
    };
}
