//! Recursive-descent parser for `.nova` files.

use std::{collections::BTreeMap, fmt};

use crate::{
    ast::*,
    lexer::{tokenize, LexError, Span, Token, TokenKind},
};

/// Parse error with exact source span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Location in source.
    pub span: Span,
    /// Human-readable error message.
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "parse error at {}: {}", self.span, self.message)
    }
}

impl std::error::Error for ParseError {}

impl From<LexError> for ParseError {
    fn from(err: LexError) -> Self {
        Self {
            span: err.span,
            message: err.message,
        }
    }
}

/// Parses a complete `.nova` source string into a [`NovaFile`] AST.
pub fn parse_nova(src: &str) -> Result<NovaFile, ParseError> {
    let tokens = tokenize(src)?;
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_file()
}

/// Parse a single named record document such as `bundle { ... }`.
///
/// The opening keyword and record are required. Trailing declarations or
/// values are rejected.
pub fn parse_record_document(src: &str, keyword: &str) -> Result<CallArgValue, ParseError> {
    let tokens = tokenize(src)?;
    let mut parser = Parser { tokens, pos: 0 };
    let (found, span) = parser.expect_ident(keyword)?;
    if found != keyword {
        return Err(ParseError {
            span,
            message: format!("expected `{keyword}`, got `{found}`"),
        });
    }
    let body = parser.parse_record_body()?;
    parser.expect(&TokenKind::Eof, "end of file")?;
    Ok(body)
}

/// Parse consecutive named record declarations and retain their starting spans.
pub fn parse_record_documents(src: &str) -> Result<Vec<(String, Span, CallArgValue)>, ParseError> {
    let tokens = tokenize(src)?;
    let mut parser = Parser { tokens, pos: 0 };
    let mut declarations = Vec::new();
    while parser.peek().kind != TokenKind::Eof {
        let (keyword, span) = parser.expect_ident("declaration keyword")?;
        let body = parser.parse_record_body()?;
        declarations.push((keyword, span, body));
    }
    Ok(declarations)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("EOF token"))
    }

    fn peek_n(&self, n: usize) -> &Token {
        self.tokens
            .get(self.pos + n)
            .unwrap_or_else(|| self.tokens.last().expect("EOF token"))
    }

    fn bump(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn span(&self) -> Span {
        self.peek().span
    }

    fn err<T>(&self, msg: impl Into<String>) -> Result<T, ParseError> {
        Err(ParseError {
            span: self.span(),
            message: msg.into(),
        })
    }

    fn eat(&mut self, expected: &TokenKind) -> bool {
        if &self.peek().kind == expected {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eat_comma(&mut self) {
        self.eat(&TokenKind::Comma);
    }

    fn expect(&mut self, expected: &TokenKind, label: &str) -> Result<Span, ParseError> {
        if &self.peek().kind == expected {
            Ok(self.bump().span)
        } else {
            self.err(format!("expected {label}, got {:?}", self.peek().kind))
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), ParseError> {
        match &self.peek().kind {
            TokenKind::Ident(s) => {
                let s = s.clone();
                let sp = self.bump().span;
                Ok((s, sp))
            }
            other => self.err(format!("expected {label}, got {other:?}")),
        }
    }

    fn expect_keyword(&mut self, kw: &str) -> Result<Span, ParseError> {
        match &self.peek().kind {
            TokenKind::Ident(s) if s == kw => Ok(self.bump().span),
            other => self.err(format!("expected `{kw}`, got {other:?}")),
        }
    }

    fn peek_keyword(&self, kw: &str) -> bool {
        matches!(&self.peek().kind, TokenKind::Ident(s) if s == kw)
    }

    fn expect_str(&mut self) -> Result<String, ParseError> {
        match &self.peek().kind {
            TokenKind::Str(s) => {
                let s = s.clone();
                self.bump();
                Ok(s)
            }
            other => self.err(format!("expected string literal, got {other:?}")),
        }
    }

    fn expect_slash_id(&mut self) -> Result<SlashId, ParseError> {
        match &self.peek().kind {
            TokenKind::SlashId(s) => {
                let id = SlashId(s.clone());
                self.bump();
                Ok(id)
            }
            other => self.err(format!(
                "expected slash-namespaced id (`mod/name`), got {other:?}"
            )),
        }
    }

    /// The id after `once`: `<mod>/<name>` for a global handler, a local name
    /// for a scenario handler. The compiler and the scenario lint check
    /// which one the owner takes.
    fn expect_handler_id(&mut self) -> Result<SlashId, ParseError> {
        match &self.peek().kind {
            TokenKind::SlashId(s) => {
                let id = SlashId(s.clone());
                self.bump();
                Ok(id)
            }
            TokenKind::Ident(s) if !matches!(s.as_str(), "label" | "at") => {
                let id = SlashId(s.clone());
                self.bump();
                Ok(id)
            }
            other => self.err(format!(
                "`once` needs the handler's id (`once <mod>/<name>` global, `once <name>` in a scenario), got {other:?}"
            )),
        }
    }

    fn expect_id_pattern(&mut self) -> Result<IdPattern, ParseError> {
        match &self.peek().kind {
            TokenKind::Star => {
                self.bump();
                Ok(IdPattern::Any)
            }
            TokenKind::NamespaceWildcard(ns) => {
                let ns = ns.clone();
                self.bump();
                Ok(IdPattern::Namespace(ns))
            }
            TokenKind::SlashId(s) => {
                let id = SlashId(s.clone());
                self.bump();
                Ok(IdPattern::Exact(id))
            }
            other => self.err(format!(
                "expected id pattern (`*`, `mod/*`, or `mod/name`), got {other:?}"
            )),
        }
    }

    fn expect_u64(&mut self) -> Result<u64, ParseError> {
        match self.peek().kind {
            TokenKind::Int(v) if v >= 0 => {
                self.bump();
                Ok(v as u64)
            }
            ref other => self.err(format!("expected non-negative integer, got {other:?}")),
        }
    }

    fn expect_u32(&mut self) -> Result<u32, ParseError> {
        let v = self.expect_u64()?;
        u32::try_from(v).map_err(|_| ParseError {
            span: self.span(),
            message: format!("integer {v} overflows u32"),
        })
    }

    fn expect_f64(&mut self) -> Result<f64, ParseError> {
        let neg = self.eat(&TokenKind::Minus);
        let val = match self.peek().kind {
            TokenKind::Int(v) => {
                self.bump();
                v as f64
            }
            TokenKind::Float(v) => {
                self.bump();
                v
            }
            ref other => return self.err(format!("expected number, got {other:?}")),
        };
        Ok(if neg { -val } else { val })
    }

    fn expect_bool(&mut self) -> Result<bool, ParseError> {
        match &self.peek().kind {
            TokenKind::Ident(s) if s == "true" => {
                self.bump();
                Ok(true)
            }
            TokenKind::Ident(s) if s == "false" => {
                self.bump();
                Ok(false)
            }
            other => self.err(format!("expected boolean, got {other:?}")),
        }
    }

    fn expect_duration(&mut self) -> Result<f64, ParseError> {
        match self.peek().kind {
            TokenKind::DurationSecs(v) => {
                self.bump();
                Ok(v)
            }
            ref other => self.err(format!("expected duration (e.g. `6s`), got {other:?}")),
        }
    }

    fn expect_int_range(&mut self) -> Result<IntRange, ParseError> {
        let min = self.expect_u64()?;
        if self.eat(&TokenKind::DotDot) {
            let max = self.expect_u64()?;
            Ok(IntRange { min, max })
        } else {
            Ok(IntRange::exact(min))
        }
    }

    fn expect_float_range(&mut self) -> Result<FloatRange, ParseError> {
        let min = self.expect_f64()?;
        self.expect(&TokenKind::DotDot, "`..`")?;
        let max = self.expect_f64()?;
        Ok(FloatRange { min, max })
    }

    fn expect_vec3(&mut self) -> Result<[f64; 3], ParseError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let x = self.expect_f64()?;
        self.expect(&TokenKind::Comma, "`,`")?;
        let y = self.expect_f64()?;
        self.expect(&TokenKind::Comma, "`,`")?;
        let z = self.expect_f64()?;
        self.eat_comma();
        self.expect(&TokenKind::RParen, "`)`")?;
        Ok([x, y, z])
    }

    fn expect_slash_id_list(&mut self) -> Result<Vec<SlashId>, ParseError> {
        self.expect(&TokenKind::LBracket, "`[`")?;
        let mut out = Vec::new();
        while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
            out.push(self.expect_slash_id()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(out)
    }

    fn expect_str_list(&mut self) -> Result<Vec<String>, ParseError> {
        self.expect(&TokenKind::LBracket, "`[`")?;
        let mut out = Vec::new();
        while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
            out.push(self.expect_str()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(out)
    }

    fn parse_file(&mut self) -> Result<NovaFile, ParseError> {
        let mut mod_header = None;
        let mut decls = Vec::new();

        if self.peek_keyword("mod") {
            let span = self.peek().span;
            self.bump();
            mod_header = Some(ModHeader {
                name: self.expect_str()?,
                span,
            });
        }

        while self.peek().kind != TokenKind::Eof {
            let (kw, sp) = self.expect_ident("top-level declaration keyword")?;
            let decl = match kw.as_str() {
                "consts" => Decl::Consts(self.parse_consts(sp)?),
                "hull_repair" => Decl::HullRepair(self.parse_hull_repair(sp)?),
                "item" => Decl::Item(self.parse_item(sp)?),
                "section" => Decl::Section(self.parse_section(sp)?),
                "recipe" => Decl::Recipe(self.parse_recipe(sp)?),
                "research" => Decl::Research(self.parse_research(sp)?),
                "cargo" => Decl::Cargo(self.parse_cargo_decl(sp)?),
                "asteroid" => Decl::Asteroid(self.parse_asteroid(sp)?),
                "world" => Decl::World(self.parse_world()?),
                "on" => {
                    return Err(ParseError {
                        span: sp,
                        message: "root-level `on` is not allowed; put the handler in `world { ... }` or `scenario <id> { ... }`".into(),
                    });
                }
                "faction_profile" => Decl::FactionProfile(self.parse_faction_profile(sp)?),
                "ship" => Decl::Ship(self.parse_hull_blueprint(sp)?),
                "station" => Decl::Station(self.parse_hull_blueprint(sp)?),
                "job" => Decl::Job(self.parse_job(sp)?),
                "start_role" => Decl::StartRole(self.parse_start_role(sp)?),
                "encounter" => Decl::Encounter(self.parse_encounter(sp)?),
                "scenario" => Decl::Scenario(self.parse_scenario(sp)?),
                other => {
                    return Err(ParseError {
                        span: sp,
                        message: format!("unknown top-level declaration `{other}`"),
                    });
                }
            };
            decls.push(decl);
        }

        Ok(NovaFile { mod_header, decls })
    }

    fn parse_world(&mut self) -> Result<Vec<EventHandler>, ParseError> {
        self.expect(&TokenKind::LBrace, "`{` after `world`")?;
        let mut handlers = Vec::new();
        while self.peek().kind != TokenKind::RBrace {
            if !self.peek_keyword("on") {
                return Err(ParseError {
                    span: self.peek().span,
                    message: "`world` accepts only `on` handlers".into(),
                });
            }
            let span = self.bump().span;
            handlers.push(self.parse_event_handler(span)?);
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(handlers)
    }

    fn parse_consts(&mut self, span: Span) -> Result<ConstsDecl, ParseError> {
        let (group, sp) =
            self.expect_ident("consts group (`pricing`, `salvage`, `cargo`, `refurbishment`)")?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        match group.as_str() {
            "pricing" => {
                let mut c = PricingConsts::default();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (field, fsp) = self.expect_ident("pricing field")?;
                    self.expect(&TokenKind::Eq, "`=`")?;
                    match field.as_str() {
                        "labor_rate_per_sec" => c.labor_rate_per_sec = self.expect_f64()?,
                        "bid_ask_spread" => c.bid_ask_spread = self.expect_f64()?,
                        "scarcity_curve" => c.scarcity_curve = self.expect_f64()?,
                        "empty_stock_buffer" => c.empty_stock_buffer = self.expect_f64()?,
                        "price_mult_range" => c.price_mult_range = self.expect_float_range()?,
                        other => {
                            return Err(ParseError {
                                span: fsp,
                                message: format!("unknown `consts pricing` field `{other}`"),
                            });
                        }
                    }
                    self.eat_comma();
                }
                self.expect(&TokenKind::RBrace, "`}`")?;
                Ok(ConstsDecl::Pricing(c))
            }
            "salvage" => {
                let mut c = SalvageConsts::default();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (field, fsp) = self.expect_ident("salvage field")?;
                    self.expect(&TokenKind::Eq, "`=`")?;
                    match field.as_str() {
                        "default_strip_yield" => c.default_strip_yield = self.expect_f64()?,
                        other => {
                            return Err(ParseError {
                                span: fsp,
                                message: format!("unknown `consts salvage` field `{other}`"),
                            });
                        }
                    }
                    self.eat_comma();
                }
                self.expect(&TokenKind::RBrace, "`}`")?;
                Ok(ConstsDecl::Salvage(c))
            }
            "cargo" => {
                let mut c = CargoConsts::default();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (field, fsp) = self.expect_ident("cargo const field")?;
                    self.expect(&TokenKind::Eq, "`=`")?;
                    match field.as_str() {
                        "hull_section_cargo_g" => c.hull_section_cargo_g = self.expect_u64()?,
                        "canister_max_mass_g" => c.canister_max_mass_g = self.expect_u64()?,
                        "credits_adv_scale" => c.credits_adv_scale = self.parse_expr()?,
                        "item_qty_adv_scale" => c.item_qty_adv_scale = self.parse_expr()?,
                        other => {
                            return Err(ParseError {
                                span: fsp,
                                message: format!("unknown `consts cargo` field `{other}`"),
                            });
                        }
                    }
                    self.eat_comma();
                }
                self.expect(&TokenKind::RBrace, "`}`")?;
                Ok(ConstsDecl::Cargo(c))
            }
            "refurbishment" => {
                let mut ship_min_units = None;
                let mut ship_basket = None;
                let mut station_part = None;
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (field, fsp) = self.expect_ident("refurbishment field")?;
                    self.expect(&TokenKind::Eq, "`=`")?;
                    match field.as_str() {
                        "ship_min_units" => ship_min_units = Some(self.expect_u32()?),
                        "ship_basket" => ship_basket = Some(self.expect_slash_id_list()?),
                        "station_part" => station_part = Some(self.expect_slash_id()?),
                        other => {
                            return Err(ParseError {
                                span: fsp,
                                message: format!("unknown `consts refurbishment` field `{other}`"),
                            });
                        }
                    }
                    self.eat_comma();
                }
                self.expect(&TokenKind::RBrace, "`}`")?;
                let required = |field: &str| ParseError {
                    span,
                    message: format!("`consts refurbishment` requires `{field}`"),
                };
                Ok(ConstsDecl::Refurbishment(RefurbishmentConsts {
                    ship_min_units: ship_min_units.ok_or_else(|| required("ship_min_units"))?,
                    ship_basket: ship_basket.ok_or_else(|| required("ship_basket"))?,
                    station_part: station_part.ok_or_else(|| required("station_part"))?,
                    span,
                }))
            }
            other => Err(ParseError {
                span: sp,
                message: format!("unknown consts group `{other}`"),
            }),
        }
    }

    fn parse_hull_repair(&mut self, span: Span) -> Result<HullRepairDecl, ParseError> {
        let target = self.expect_id_pattern()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut item = None;
        let mut health = None;
        let mut duration_secs = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("hull_repair field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "item" => item = Some(self.expect_slash_id()?),
                "health" => health = Some(self.expect_f64()?),
                "duration" => duration_secs = Some(self.expect_duration()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `hull_repair` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(HullRepairDecl {
            target,
            item: item.ok_or_else(|| ParseError {
                span,
                message: "`hull_repair` requires `item`".to_string(),
            })?,
            health: health.ok_or_else(|| ParseError {
                span,
                message: "`hull_repair` requires `health`".to_string(),
            })?,
            duration_secs: duration_secs.ok_or_else(|| ParseError {
                span,
                message: "`hull_repair` requires `duration`".to_string(),
            })?,
            span,
        })
    }

    fn parse_item(&mut self, span: Span) -> Result<ItemDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut description = None;
        let mut category = None;
        let mut mass_g = None;
        let mut target_price_cr = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("item field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "description" => description = Some(self.expect_str()?),
                "category" => category = Some(self.expect_item_category()?),
                "mass_g" => mass_g = Some(self.expect_u64()?),
                "target_price_cr" => target_price_cr = Some(self.expect_u64()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `item` field `{other}` (items carry only name, description, category, mass_g, target_price_cr)"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`item` requires `name`".to_string(),
            })?,
            description: description.ok_or_else(|| ParseError {
                span,
                message: "`item` requires `description`".to_string(),
            })?,
            category: category.ok_or_else(|| ParseError {
                span,
                message: "`item` requires `category`".to_string(),
            })?,
            mass_g: mass_g.ok_or_else(|| ParseError {
                span,
                message: "`item` requires `mass_g`".to_string(),
            })?,
            target_price_cr,
            span,
        })
    }

    fn parse_section(&mut self, span: Span) -> Result<SectionDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut description = None;
        let mut health = None;
        let mut density = None;
        let mut collider = None;
        let mut link_points = None;
        let mut strip_yield = None;
        let mut strip_keep = None;
        let mut kind = None;

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("section field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "description" => description = Some(self.expect_str()?),
                "integrity" => health = Some(self.expect_f64()?),
                "density" => density = Some(self.expect_f64()?),
                "collider" => collider = Some(self.parse_collider()?),
                "link_points" => link_points = Some(self.parse_link_points()?),
                "strip_yield" => strip_yield = Some(self.expect_f64()?),
                "strip_keep" => strip_keep = Some(self.expect_slash_id()?),
                "kind" => kind = Some(self.parse_section_kind()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `section` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(SectionDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `name`".to_string(),
            })?,
            description: description.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `description`".to_string(),
            })?,
            health: health.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `integrity`".to_string(),
            })?,
            density: density.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `density`".to_string(),
            })?,
            collider: collider.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `collider`".to_string(),
            })?,
            link_points: link_points.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `link_points`".to_string(),
            })?,
            strip_yield,
            strip_keep,
            kind: kind.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `kind`".to_string(),
            })?,
            span,
        })
    }

    fn parse_collider(&mut self) -> Result<ColliderShape, ParseError> {
        let call = self.parse_call_expr()?;
        match call.name.as_str() {
            "cuboid" => {
                let x = call_f64(&call, "x", 0)?;
                let y = call_f64(&call, "y", 1)?;
                let z = call_f64(&call, "z", 2)?;
                Ok(ColliderShape::Cuboid([x, y, z]))
            }
            "sphere" => Ok(ColliderShape::Sphere(call_f64(&call, "radius", 0)?)),
            "capsule" => Ok(ColliderShape::Capsule {
                radius: call_f64(&call, "radius", 0)?,
                length: call_f64(&call, "length", 1)?,
            }),
            "cylinder" => Ok(ColliderShape::Cylinder {
                radius: call_f64(&call, "radius", 0)?,
                height: call_f64(&call, "height", 1)?,
            }),
            other => Err(ParseError {
                span: call.span,
                message: format!("unknown collider `{other}`"),
            }),
        }
    }

    fn parse_link_points(&mut self) -> Result<LinkPointsSpec, ParseError> {
        if self.peek_keyword("all_six_faces") {
            let call = self.parse_call_expr()?;
            if !call.args.is_empty() {
                return Err(ParseError {
                    span: call.span,
                    message: "`all_six_faces()` takes no arguments".to_string(),
                });
            }
            return Ok(LinkPointsSpec::AllSixFaces);
        }
        self.expect(&TokenKind::LBracket, "`[`")?;
        let mut sockets = Vec::new();
        while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
            let call = self.parse_call_expr()?;
            if call.name != "socket" {
                return Err(ParseError {
                    span: call.span,
                    message: format!("expected `socket(...)`, got `{}`", call.name),
                });
            }
            let id = match call.arg("id", 0) {
                Some(CallArgValue::Str(id)) if !id.is_empty() => id.clone(),
                _ => {
                    return Err(ParseError {
                        span: call.span,
                        message: "`socket` requires a non-empty string `id`".to_string(),
                    })
                }
            };
            let pos = call_vec3(&call, "pos", 1)?;
            let normal = call_vec3(&call, "normal", 2)?;
            sockets.push(LinkSocket { id, pos, normal });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(LinkPointsSpec::Sockets(sockets))
    }

    fn parse_section_kind(&mut self) -> Result<SectionKind, ParseError> {
        let call = self.parse_call_expr()?;
        let mut args = KindArgs::new(&call)?;
        let kind = match call.name.as_str() {
            "hull" => SectionKind::Hull,
            "thruster" => SectionKind::Thruster {
                magnitude: args.f64("magnitude")?,
            },
            "controller" => SectionKind::Controller {
                torque: args.f64("torque")?,
                steering_lag_secs: args.secs("steering_lag")?,
            },
            "turret" => SectionKind::Turret {
                ammo: args.slash_id("ammo")?,
                muzzle_speed_mps: args.f64("muzzle_speed_mps")?,
                range_m: args.f64("range_m")?,
                damage: args.f64("damage")?,
                damage_type: match args.ident("damage_type")?.as_str() {
                    "kinetic" => BulletDamageType::Kinetic,
                    "pierce" => BulletDamageType::Pierce,
                    other => {
                        return Err(ParseError {
                            span: call.span,
                            message: format!(
                                "`turret` `damage_type` must be `kinetic` or `pierce`, got \
                                 `{other}`"
                            ),
                        })
                    }
                },
                magazine: args.magazine()?,
                pivots: args
                    .calls("pivots", "pivot")?
                    .into_iter()
                    .map(|pivot| {
                        let mut pivot = KindArgs::new(pivot)?;
                        let decl = TurretPivotDecl {
                            role: pivot.str("role")?,
                            speed_deg_s: pivot.f64("speed_deg_s")?,
                            min_deg: pivot.optional_f64("min_deg")?,
                            max_deg: pivot.optional_f64("max_deg")?,
                        };
                        pivot.finish()?;
                        Ok(decl)
                    })
                    .collect::<Result<_, ParseError>>()?,
                muzzles: args
                    .calls("muzzles", "muzzle")?
                    .into_iter()
                    .map(|muzzle| {
                        let mut muzzle = KindArgs::new(muzzle)?;
                        let decl = TurretMuzzleDecl {
                            id: muzzle.str("id")?,
                            rpm: muzzle.f64("rpm")?,
                        };
                        muzzle.finish()?;
                        Ok(decl)
                    })
                    .collect::<Result<_, ParseError>>()?,
            },
            "torpedo" => {
                let lifetime_secs = args.secs("lifetime")?;
                let acceleration_mps2 = args.f64("acceleration_mps2")?;
                let burn_secs = args.secs("burn_time")?;
                let ignition_delay_secs = args.secs("ignition_delay")?;
                if ![lifetime_secs, acceleration_mps2, burn_secs]
                    .into_iter()
                    .all(|value| (value as f32).is_finite() && value as f32 > 0.0)
                {
                    return Err(args.error("torpedo motor requires positive finite lifetime, acceleration and burn time".to_string()));
                }
                if !((ignition_delay_secs as f32).is_finite()
                    && ignition_delay_secs >= 0.0
                    && ignition_delay_secs + burn_secs <= lifetime_secs)
                {
                    return Err(args.error(
                        "torpedo lifetime must cover ignition delay and burn time".to_string(),
                    ));
                }
                SectionKind::Torpedo {
                    ammo: args.slash_id("ammo")?,
                    rpm: args.f64("rpm")?,
                    launch_speed_mps: args.f64("launch_speed_mps")?,
                    lifetime_secs,
                    acceleration_mps2,
                    burn_secs,
                    arm_secs: args.secs("arm_time")?,
                    arm_distance_m: args.f64("arm_distance_m")?,
                    ignition_delay_secs,
                    nav_constant: args.f64("nav_constant")?,
                    blast_radius_m: args.f64("blast_radius_m")?,
                    blast_damage: args.f64("blast_damage")?,
                    health: args.f64("health")?,
                    weave_angle_deg: args.f64("weave_angle_deg")?,
                    weave_rate_deg_s: args.f64("weave_rate_deg_s")?,
                    magazine: args.magazine()?,
                }
            }
            "railgun" => SectionKind::Railgun {
                ammo: args.slash_id("ammo")?,
                charge_secs: args.secs("charge")?,
                speed_mps: args.f64("speed_mps")?,
                range_m: args.f64("range_m")?,
                damage: args.f64("damage")?,
                power: args.f64("power")?,
                rake_radius_m: args.optional_f64("rake_radius_m")?,
                recoil: args.f64("recoil")?,
                magazine: args.magazine()?,
            },
            "docking" => SectionKind::Docking {
                capture_radius_m: args.f64("capture_radius_m")?,
                capture_angle_deg: args.f64("capture_angle_deg")?,
                max_speed_mps: args.f64("max_speed_mps")?,
                max_angular_speed_deg_s: args.f64("max_angular_speed_deg_s")?,
            },
            "cargo_intake" => SectionKind::CargoIntake {
                reach_m: args.f64("reach_m")?,
                pull_speed_mps: args.f64("pull_speed_mps")?,
                capture_gap_m: args.f64("capture_gap_m")?,
                aperture_width_m: args.f64("aperture_width_m")?,
                aperture_height_m: args.f64("aperture_height_m")?,
                eject_speed_mps: args.f64("eject_speed_mps")?,
            },
            "mining" => SectionKind::Mining {
                range_m: args.f64("range_m")?,
                pulse_interval_secs: args.secs("pulse_interval")?,
                carve_radius_cells: args.f64("carve_radius_cells")?,
            },
            other => {
                return Err(ParseError {
                    span: call.span,
                    message: format!("unknown section kind `{other}`"),
                })
            }
        };
        args.finish()?;
        Ok(kind)
    }

    fn parse_recipe(&mut self, span: Span) -> Result<RecipeDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut duration_secs = None;

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) =
                self.expect_ident("recipe field (`inputs`, `outputs`, `duration`)")?;
            match field.as_str() {
                "inputs" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let item_id = self.expect_slash_id()?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        let count = self.expect_u64()?;
                        inputs.push((item_id, count));
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                "outputs" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (kind_kw, ksp) =
                            self.expect_ident("output kind (`item` or `section`)")?;
                        let kind = match kind_kw.as_str() {
                            "item" => RecipeOutputKind::Item,
                            "section" => RecipeOutputKind::Section,
                            other => {
                                return Err(ParseError {
                                    span: ksp,
                                    message: format!(
                                        "expected `item` or `section` in recipe outputs, got `{other}`"
                                    ),
                                });
                            }
                        };
                        let out_id = self.expect_slash_id()?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        let count = self.expect_u64()?;
                        outputs.push(RecipeOutput {
                            kind,
                            id: out_id,
                            count,
                        });
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                "duration" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    duration_secs = Some(self.expect_duration()?);
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `recipe` field `{other}` (recipes carry only inputs, outputs, optional duration)"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(RecipeDecl {
            id,
            inputs,
            outputs,
            duration_secs,
            span,
        })
    }

    fn parse_research(&mut self, span: Span) -> Result<ResearchDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut description = None;
        let mut needs = Vec::new();
        let mut repeats = false;
        let mut repeat_scale = None;
        let mut cost = Vec::new();
        let mut effects = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("research field")?;
            match field.as_str() {
                "name" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    name = Some(self.expect_str()?);
                }
                "description" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    description = Some(self.expect_str()?);
                }
                "needs" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    needs = self.expect_slash_id_list()?;
                }
                "repeats" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    repeats = self.expect_bool()?;
                }
                "repeat_scale" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    repeat_scale = Some(self.parse_expr()?);
                }
                "cost" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let count = self.expect_u64()?;
                        self.expect_keyword("x")?;
                        let item = self.expect_slash_id()?;
                        self.expect_keyword("duration")?;
                        let duration_secs = self.expect_duration()?;
                        cost.push(ResearchCostLine {
                            count,
                            item,
                            duration_secs,
                        });
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                "effects" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    effects = self.parse_call_list()?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `research` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(ResearchDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`research` requires `name`".to_string(),
            })?,
            description: description.ok_or_else(|| ParseError {
                span,
                message: "`research` requires `description`".to_string(),
            })?,
            needs,
            repeats,
            repeat_scale,
            cost,
            effects,
            span,
        })
    }

    fn parse_cargo_decl(&mut self, span: Span) -> Result<CargoDecl, ParseError> {
        let id = self.expect_slash_id()?;
        let body = self.parse_cargo_body()?;
        Ok(CargoDecl { id, body, span })
    }

    fn parse_cargo_body(&mut self) -> Result<CargoBody, ParseError> {
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut credits = None;
        let mut rolls = 0u32;
        let mut items = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("cargo field (`credits`, `rolls`, `items`)")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "credits" => credits = Some(self.expect_int_range()?),
                "rolls" => rolls = self.expect_u32()?,
                "items" => {
                    self.expect(&TokenKind::LBracket, "`[`")?;
                    while self.peek().kind != TokenKind::RBracket
                        && self.peek().kind != TokenKind::Eof
                    {
                        items.push(self.parse_cargo_item_entry()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBracket, "`]`")?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!(
                            "unknown `cargo` field `{other}` (use `credits`, `rolls`, and single-list `items`)"
                        ),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(CargoBody {
            credits,
            rolls,
            items,
        })
    }

    fn parse_cargo_item_entry(&mut self) -> Result<CargoItemEntry, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut item = None;
        let mut qty = None;
        let mut weight = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("cargo item field (`item`, `qty`, `weight`)")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "item" => item = Some(self.expect_slash_id()?),
                "qty" => qty = Some(self.expect_int_range()?),
                "weight" => weight = Some(self.expect_u32()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown cargo item field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(CargoItemEntry {
            item: item.ok_or_else(|| ParseError {
                span: sp,
                message: "cargo item entry requires `item`".to_string(),
            })?,
            qty: qty.ok_or_else(|| ParseError {
                span: sp,
                message: "cargo item entry requires `qty`".to_string(),
            })?,
            weight,
        })
    }

    fn parse_asteroid(&mut self, span: Span) -> Result<AsteroidDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut kind = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("asteroid field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "kind" => kind = Some(self.expect_ident("asteroid kind")?.0),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `asteroid` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(AsteroidDecl {
            id,
            kind: kind.ok_or_else(|| ParseError {
                span,
                message: "`asteroid` requires `kind`".to_string(),
            })?,
            span,
        })
    }

    fn parse_event_handler(&mut self, span: Span) -> Result<EventHandler, ParseError> {
        let (event, _) = self.expect_ident("event name (e.g. `OnStart`, `OnItemUsed`)")?;
        let once = if self.peek_keyword("once") {
            self.bump();
            Some(self.expect_handler_id()?)
        } else {
            None
        };
        let label = if self.peek_keyword("label") {
            self.bump();
            Some(self.expect_str()?)
        } else {
            None
        };
        let at = if self.peek_keyword("at") {
            let at_span = self.bump().span;
            match self.parse_call_arg_value()? {
                CallArgValue::Tuple(items) => match items.as_slice() {
                    [x, y] => match (number_of(x), number_of(y)) {
                        (Some(x), Some(y)) => Some([x, y]),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            }
            .map(Some)
            .ok_or_else(|| ParseError {
                span: at_span,
                message: "`at` takes a canvas point `(x, y)`".to_string(),
            })?
        } else {
            None
        };
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut filters = Vec::new();
        let mut actions = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            if self.peek_keyword("filter") {
                self.bump();
                loop {
                    filters.push(self.parse_call_expr()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
            } else {
                actions.push(self.parse_call_expr()?);
                self.eat_comma();
            }
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(EventHandler {
            event,
            once,
            label,
            at,
            filters,
            actions,
            span,
        })
    }

    fn parse_surface_finish(&mut self) -> Result<SurfaceFinish, ParseError> {
        if self.eat(&TokenKind::LParen) {
            let color = self.expect_str()?;
            self.expect(&TokenKind::Comma, "`,`")?;
            let roughness = self.expect_f64()?;
            self.expect(&TokenKind::Comma, "`,`")?;
            let metallic = self.expect_f64()?;
            self.eat_comma();
            self.expect(&TokenKind::RParen, "`)`")?;
            return Ok(SurfaceFinish {
                color,
                roughness,
                metallic,
            });
        }
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut color = None;
        let mut roughness = None;
        let mut metallic = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("finish field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "color" => color = Some(self.expect_str()?),
                "roughness" => roughness = Some(self.expect_f64()?),
                "metallic" => metallic = Some(self.expect_f64()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown surface finish field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(SurfaceFinish {
            color: color.ok_or_else(|| ParseError {
                span: sp,
                message: "surface finish requires `color`".to_string(),
            })?,
            roughness: roughness.ok_or_else(|| ParseError {
                span: sp,
                message: "surface finish requires `roughness`".to_string(),
            })?,
            metallic: metallic.ok_or_else(|| ParseError {
                span: sp,
                message: "surface finish requires `metallic`".to_string(),
            })?,
        })
    }

    fn parse_faction_profile(&mut self, span: Span) -> Result<FactionProfileDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut name_variants = Vec::new();
        let mut roles = BTreeMap::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("faction_profile field")?;
            match field.as_str() {
                "name" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    name = Some(self.expect_str()?);
                }
                "name_variants" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    name_variants = self.expect_str_list()?;
                }
                "roles" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (role_name, _) = self.expect_ident("faction role name")?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        roles.insert(role_name, self.parse_faction_role_profile()?);
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `faction_profile` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(FactionProfileDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`faction_profile` requires `name`".to_string(),
            })?,
            name_variants,
            roles,
            span,
        })
    }

    fn parse_faction_role_profile(&mut self) -> Result<FactionRoleProfile, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut top = None;
        let mut wall = None;
        let mut style = None;
        let mut blueprints = Vec::new();
        let mut cargo = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("faction role field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "colors" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (side, ssp) = self.expect_ident("color surface (`top` or `wall`)")?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        let finish = self.parse_surface_finish()?;
                        match side.as_str() {
                            "top" => top = Some(finish),
                            "wall" => wall = Some(finish),
                            other => {
                                return Err(ParseError {
                                    span: ssp,
                                    message: format!("unknown color surface `{other}`"),
                                });
                            }
                        }
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                "style" => style = Some(self.expect_slash_id()?),
                "blueprints" => blueprints = self.expect_slash_id_list()?,
                "cargo" => cargo = self.expect_slash_id_list()?,
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown faction role field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(FactionRoleProfile {
            top: top.ok_or_else(|| ParseError {
                span: sp,
                message: "faction role requires `colors.top`".to_string(),
            })?,
            wall: wall.ok_or_else(|| ParseError {
                span: sp,
                message: "faction role requires `colors.wall`".to_string(),
            })?,
            style: style.ok_or_else(|| ParseError {
                span: sp,
                message: "faction role requires `style`".to_string(),
            })?,
            blueprints,
            cargo,
        })
    }

    fn parse_hull_blueprint(&mut self, span: Span) -> Result<HullBlueprintDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut prop = false;
        let mut sections = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("blueprint field (`name`, `prop`, `sections`)")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "prop" => prop = self.expect_bool()?,
                "sections" => {
                    self.expect(&TokenKind::LBracket, "`[`")?;
                    while self.peek().kind != TokenKind::RBracket
                        && self.peek().kind != TokenKind::Eof
                    {
                        sections.push(self.parse_placed_section()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBracket, "`]`")?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!(
                            "unknown blueprint field `{other}` (`ship` and `station` are pure blueprints carrying only `name`, `prop` and `sections`)"
                        ),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(HullBlueprintDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "blueprint requires `name`".to_string(),
            })?,
            prop,
            sections,
            span,
        })
    }

    fn parse_placed_section(&mut self) -> Result<PlacedSection, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut id = None;
        let mut section = None;
        let mut pos = None;
        let mut rot = [0.0, 0.0, 0.0];
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("placed section field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "id" => id = Some(self.expect_str()?),
                "section" => section = Some(self.expect_slash_id()?),
                "pos" => pos = Some(self.expect_vec3()?),
                "rot" => rot = self.expect_vec3()?,
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown placed section field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(PlacedSection {
            id: id.ok_or_else(|| ParseError {
                span: sp,
                message: "placed section requires `id`".to_string(),
            })?,
            section: section.ok_or_else(|| ParseError {
                span: sp,
                message: "placed section requires `section`".to_string(),
            })?,
            pos: pos.ok_or_else(|| ParseError {
                span: sp,
                message: "placed section requires `pos`".to_string(),
            })?,
            rot,
        })
    }

    fn expect_item_category(&mut self) -> Result<ItemCategoryType, ParseError> {
        let (keyword, span) = self.expect_ident("item category")?;
        ItemCategoryType::from_keyword(&keyword).ok_or_else(|| ParseError {
            span,
            message: format!(
                "unknown item category `{keyword}` (expected one of {})",
                ItemCategoryType::ALL
                    .map(|category| format!("`{}`", category.keyword()))
                    .join(", ")
            ),
        })
    }

    fn parse_job(&mut self, span: Span) -> Result<JobDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut kind = None;
        let mut weight = None;
        let mut player_filter = None;
        let mut items = Vec::new();
        let mut category = None;
        let mut qty = None;
        let mut targets = Vec::new();
        let mut reward_cr = None;

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("job field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "kind" => {
                    let (k, ksp) = self.expect_ident("job kind")?;
                    kind = Some(match k.as_str() {
                        "delivery" => JobKind::Delivery,
                        "salvage" => JobKind::Salvage,
                        "escort" => JobKind::Escort,
                        "distress" => JobKind::Distress,
                        "bounty" => JobKind::Bounty,
                        "supply" => JobKind::Supply,
                        "own_station" => JobKind::OwnStation,
                        "raid_ships" => JobKind::RaidShips,
                        other => {
                            return Err(ParseError {
                                span: ksp,
                                message: format!("unknown job kind `{other}`"),
                            });
                        }
                    });
                }
                "weight" => weight = Some(self.expect_u32()?),
                "player_filter" => player_filter = Some(self.parse_call_arg_value()?),
                "items" => items = self.expect_slash_id_list()?,
                "category" => category = Some(self.expect_item_category()?),
                "qty" => qty = Some(self.expect_int_range()?),
                "targets" => targets = self.expect_slash_id_list()?,
                "reward_cr" => reward_cr = Some(self.parse_expr()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `job` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(JobDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`job` requires `name`".to_string(),
            })?,
            kind: kind.ok_or_else(|| ParseError {
                span,
                message: "`job` requires `kind`".to_string(),
            })?,
            weight: weight.ok_or_else(|| ParseError {
                span,
                message: "`job` requires `weight`".to_string(),
            })?,
            player_filter,
            items,
            category,
            qty,
            targets,
            reward_cr: reward_cr.ok_or_else(|| ParseError {
                span,
                message: "`job` requires `reward_cr`".to_string(),
            })?,
            span,
        })
    }

    fn parse_start_role(&mut self, span: Span) -> Result<StartRoleDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut icon = None;
        let mut difficulty = None;
        let mut description = None;
        let mut lore = None;
        let mut ship = None;
        let mut style = None;
        let mut cargo = None;
        let mut goal = None;
        let mut grants = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("start_role field")?;
            match field.as_str() {
                "name" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    name = Some(self.expect_str()?);
                }
                "icon" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    icon = Some(self.expect_ident("icon name")?.0);
                }
                "difficulty" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    difficulty = Some(self.expect_u32()?);
                }
                "description" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    description = Some(self.expect_str()?);
                }
                "lore" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    lore = Some(self.expect_str()?);
                }
                "ship" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    ship = Some(self.expect_slash_id()?);
                }
                "style" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    style = Some(self.expect_slash_id()?);
                }
                "cargo" => {
                    if self.eat(&TokenKind::Eq) {
                        cargo = Some(CargoSpec::Ref(self.expect_slash_id()?));
                    } else {
                        cargo = Some(CargoSpec::Inline(self.parse_cargo_body()?));
                    }
                }
                "goal" => {
                    goal = Some(self.parse_role_goal()?);
                }
                "grants" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    grants = self.parse_call_list()?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!(
                            "unknown `start_role` field `{other}` (credits live inside `cargo`)"
                        ),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(StartRoleDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `name`".to_string(),
            })?,
            icon: icon.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `icon`".to_string(),
            })?,
            difficulty: difficulty.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `difficulty`".to_string(),
            })?,
            description: description.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `description`".to_string(),
            })?,
            lore: lore.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `lore`".to_string(),
            })?,
            ship: ship.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `ship`".to_string(),
            })?,
            style: style.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `style`".to_string(),
            })?,
            cargo: cargo.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `cargo`".to_string(),
            })?,
            goal: goal.ok_or_else(|| ParseError {
                span,
                message: "`start_role` requires `goal`".to_string(),
            })?,
            grants,
            span,
        })
    }

    fn parse_role_goal(&mut self) -> Result<RoleGoal, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut title = None;
        let mut steps = Vec::new();
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("goal field (`title`, `steps`)")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "title" => title = Some(self.expect_str()?),
                "steps" => {
                    self.expect(&TokenKind::LBracket, "`[`")?;
                    while self.peek().kind != TokenKind::RBracket
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (id, _) = self.expect_ident("goal step id (`ore = 3 x <job>`)")?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        let count = self.expect_u64()?;
                        self.expect_keyword("x")?;
                        let job = self.expect_slash_id()?;
                        steps.push(GoalStep { id, count, job });
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBracket, "`]`")?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `goal` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(RoleGoal {
            title: title.ok_or_else(|| ParseError {
                span: sp,
                message: "`goal` requires `title`".to_string(),
            })?,
            steps,
        })
    }

    fn parse_encounter(&mut self, span: Span) -> Result<EncounterDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut weight = None;
        let mut player_filter = None;
        let mut kind = None;

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("encounter field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "weight" => weight = Some(self.expect_u32()?),
                "player_filter" => player_filter = Some(self.parse_call_arg_value()?),
                "kind" => kind = Some(self.parse_call_expr()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `encounter` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(EncounterDecl {
            id,
            weight: weight.ok_or_else(|| ParseError {
                span,
                message: "`encounter` requires `weight`".to_string(),
            })?,
            player_filter: player_filter.ok_or_else(|| ParseError {
                span,
                message: "`encounter` requires `player_filter`".to_string(),
            })?,
            kind: kind.ok_or_else(|| ParseError {
                span,
                message: "`encounter` requires `kind`".to_string(),
            })?,
            span,
        })
    }

    fn parse_scenario(&mut self, span: Span) -> Result<ScenarioDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut description = None;
        let mut role = "chapter".to_string();
        let mut cubemap = None;
        let mut world = None;
        let mut skybox_brightness = None;
        let mut thumbnail = None;
        let mut keys = None;
        let mut music = None;
        let mut watches = Vec::new();
        let mut handlers = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            if self.peek_keyword("on") {
                let hsp = self.bump().span;
                handlers.push(self.parse_event_handler(hsp)?);
                continue;
            }
            let (field, fsp) = self.expect_ident("scenario field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "description" => description = Some(self.expect_str()?),
                "role" => role = self.expect_ident("scenario role")?.0,
                "cubemap" => cubemap = Some(self.expect_str()?),
                "world" => world = Some(self.parse_call_expr()?),
                "skybox_brightness" => skybox_brightness = Some(self.expect_f64()?),
                "thumbnail" => thumbnail = Some(self.expect_str()?),
                "keys" => {
                    let not_verbs = || ParseError {
                        span: fsp,
                        message:
                            "`keys` takes a list of key row verbs, such as `[\"DRIVE\", \"STOP\"]`"
                                .to_string(),
                    };
                    let CallArgValue::List(items) = self.parse_call_arg_value()? else {
                        return Err(not_verbs());
                    };
                    let verbs = items.into_iter().map(|item| match item {
                        CallArgValue::Str(verb) => Ok(verb),
                        _ => Err(not_verbs()),
                    });
                    keys = Some(verbs.collect::<Result<_, _>>()?);
                }
                "music" if music.is_none() => music = Some(self.parse_call_expr()?),
                "music" => {
                    return Err(ParseError {
                        span: fsp,
                        message: "duplicate scenario music field".to_string(),
                    });
                }
                "watches" => {
                    let CallArgValue::List(items) = self.parse_call_arg_value()? else {
                        return Err(ParseError {
                            span: fsp,
                            message: "`watches` takes a list of watch records".to_string(),
                        });
                    };
                    watches = items;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `scenario` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(ScenarioDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`scenario` requires `name`".to_string(),
            })?,
            description: description.ok_or_else(|| ParseError {
                span,
                message: "`scenario` requires `description`".to_string(),
            })?,
            role,
            cubemap: cubemap.ok_or_else(|| ParseError {
                span,
                message: "`scenario` requires `cubemap`".to_string(),
            })?,
            world: world.ok_or_else(|| ParseError {
                span,
                message: "`scenario` requires `world`".to_string(),
            })?,
            skybox_brightness,
            thumbnail,
            keys,
            music,
            watches,
            handlers,
            span,
        })
    }

    fn parse_call_list(&mut self) -> Result<Vec<CallExpr>, ParseError> {
        self.expect(&TokenKind::LBracket, "`[`")?;
        let mut out = Vec::new();
        while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof {
            out.push(self.parse_call_expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(out)
    }

    fn parse_call_expr(&mut self) -> Result<CallExpr, ParseError> {
        let (name, span) = self.expect_ident("call name")?;
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut args = Vec::new();
        if name == "expr" {
            let e = self.parse_expr()?;
            args.push(CallArg {
                name: None,
                value: CallArgValue::Expr(e),
            });
            self.expect(&TokenKind::RParen, "`)`")?;
            return Ok(CallExpr { name, args, span });
        }
        while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
            let is_named = matches!(self.peek().kind, TokenKind::Ident(_))
                && self.peek_n(1).kind == TokenKind::Eq;
            let arg_name = if is_named {
                let (k, _) = self.expect_ident("argument name")?;
                self.expect(&TokenKind::Eq, "`=`")?;
                Some(k)
            } else {
                None
            };
            let value = self.parse_call_arg_value()?;
            args.push(CallArg {
                name: arg_name,
                value,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        Ok(CallExpr { name, args, span })
    }

    fn parse_record_body(&mut self) -> Result<CallArgValue, ParseError> {
        if self.peek().kind != TokenKind::LBrace {
            return self.err("expected a record body");
        }
        self.parse_call_arg_value()
    }

    fn parse_call_arg_value(&mut self) -> Result<CallArgValue, ParseError> {
        match &self.peek().kind {
            TokenKind::SlashId(s) => {
                let id = SlashId(s.clone());
                self.bump();
                Ok(CallArgValue::SlashId(id))
            }
            TokenKind::Str(s) => {
                let s = s.clone();
                self.bump();
                Ok(CallArgValue::Str(s))
            }
            TokenKind::DurationSecs(v) => {
                let v = *v;
                self.bump();
                Ok(CallArgValue::DurationSecs(v))
            }
            TokenKind::Percent(v) => {
                let v = *v;
                self.bump();
                Ok(CallArgValue::Percent(v))
            }
            TokenKind::Plus => {
                self.bump();
                match self.peek().kind {
                    TokenKind::Int(v) => {
                        self.bump();
                        Ok(CallArgValue::Int(v))
                    }
                    TokenKind::Float(v) => {
                        self.bump();
                        Ok(CallArgValue::Float(v))
                    }
                    TokenKind::Percent(v) => {
                        self.bump();
                        Ok(CallArgValue::Percent(v))
                    }
                    TokenKind::DurationSecs(v) => {
                        self.bump();
                        Ok(CallArgValue::DurationSecs(v))
                    }
                    ref other => self.err(format!("unexpected token after `+`: {other:?}")),
                }
            }
            TokenKind::Minus => {
                self.bump();
                match self.peek().kind {
                    TokenKind::Int(v) => {
                        self.bump();
                        Ok(CallArgValue::Int(-v))
                    }
                    TokenKind::Float(v) => {
                        self.bump();
                        Ok(CallArgValue::Float(-v))
                    }
                    TokenKind::Percent(v) => {
                        self.bump();
                        Ok(CallArgValue::Percent(-v))
                    }
                    TokenKind::DurationSecs(v) => {
                        self.bump();
                        Ok(CallArgValue::DurationSecs(-v))
                    }
                    ref other => self.err(format!("unexpected token after `-`: {other:?}")),
                }
            }
            TokenKind::Int(v) => {
                let v = *v;
                self.bump();
                Ok(CallArgValue::Int(v))
            }
            TokenKind::Float(v) => {
                let v = *v;
                self.bump();
                Ok(CallArgValue::Float(v))
            }
            TokenKind::LParen => {
                self.bump();
                let mut items = Vec::new();
                while self.peek().kind != TokenKind::RParen && self.peek().kind != TokenKind::Eof {
                    items.push(self.parse_call_arg_value()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)`")?;
                Ok(tuple_value(items))
            }
            TokenKind::LBrace => {
                let open = self.bump().span;
                let mut fields: Vec<(String, CallArgValue)> = Vec::new();
                while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
                    let (key, key_span) = match &self.peek().kind {
                        TokenKind::Str(key) => {
                            let key = key.clone();
                            (key, self.bump().span)
                        }
                        _ => self.expect_ident("record key")?,
                    };
                    if fields.iter().any(|(held, _)| *held == key) {
                        return Err(ParseError {
                            span: key_span,
                            message: format!("record key `{key}` is written twice"),
                        });
                    }
                    self.expect(&TokenKind::Eq, "`=`")?;
                    fields.push((key, self.parse_call_arg_value()?));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace, "`}`")
                    .map_err(|error| ParseError {
                        span: open,
                        message: error.message,
                    })?;
                Ok(CallArgValue::Record(fields))
            }
            TokenKind::LBracket => {
                self.bump();
                let mut list = Vec::new();
                while self.peek().kind != TokenKind::RBracket && self.peek().kind != TokenKind::Eof
                {
                    list.push(self.parse_call_arg_value()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "`]`")?;
                Ok(CallArgValue::List(list))
            }
            TokenKind::Ident(s) if s == "true" => {
                self.bump();
                Ok(CallArgValue::Bool(true))
            }
            TokenKind::Ident(s) if s == "false" => {
                self.bump();
                Ok(CallArgValue::Bool(false))
            }
            TokenKind::Ident(_) => {
                if self.peek_n(1).kind == TokenKind::LParen {
                    return Ok(CallArgValue::Call(self.parse_call_expr()?));
                }
                let (mut ident, _) = self.expect_ident("identifier")?;
                while self.eat(&TokenKind::Dot) {
                    let (seg, _) = self.expect_ident("field name after `.`")?;
                    ident.push('.');
                    ident.push_str(&seg);
                }
                Ok(CallArgValue::Ident(ident))
            }
            other => self.err(format!("unexpected call argument token {other:?}")),
        }
    }

    // ---- Pure arithmetic & comparison expression parser ----

    fn parse_expr(&mut self) -> Result<Expr, ParseError> {
        self.parse_cmp()
    }

    fn parse_cmp(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::EqEq => BinaryOp::Eq,
                TokenKind::BangEq => BinaryOp::Ne,
                TokenKind::Lt => BinaryOp::Lt,
                TokenKind::Le => BinaryOp::Le,
                TokenKind::Gt => BinaryOp::Gt,
                TokenKind::Ge => BinaryOp::Ge,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.parse_pow()?;
        loop {
            let op = match self.peek().kind {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::Div,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_pow()?;
            lhs = Expr::Binary {
                lhs: Box::new(lhs),
                op,
                rhs: Box::new(rhs),
            };
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<Expr, ParseError> {
        let base = self.parse_unary()?;
        if self.eat(&TokenKind::Caret) {
            let exp = self.parse_pow()?;
            return Ok(Expr::Binary {
                lhs: Box::new(base),
                op: BinaryOp::Pow,
                rhs: Box::new(exp),
            });
        }
        Ok(base)
    }

    fn parse_unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat(&TokenKind::Plus) {
            return self.parse_unary();
        }
        if self.eat(&TokenKind::Minus) {
            return Ok(Expr::Neg(Box::new(self.parse_unary()?)));
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, ParseError> {
        match &self.peek().kind {
            TokenKind::Int(v) => {
                let v = *v as f64;
                self.bump();
                Ok(Expr::Number(v))
            }
            TokenKind::Float(v) => {
                let v = *v;
                self.bump();
                Ok(Expr::Number(v))
            }
            TokenKind::Str(s) => {
                let s = s.clone();
                self.bump();
                Ok(Expr::Str(s))
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_expr()?;
                self.expect(&TokenKind::RParen, "`)`")?;
                Ok(inner)
            }
            // In pure arithmetic expressions, `a/b` without spaces lexes as SlashId("a/b").
            // Treat it as variable division `Var(a) / Var(b)`.
            TokenKind::SlashId(s) => {
                let Some((lhs, rhs)) = s.split_once('/') else {
                    return self.err("invalid slash token in expression");
                };
                let expr = Expr::Binary {
                    lhs: Box::new(Expr::Var(lhs.to_string())),
                    op: BinaryOp::Div,
                    rhs: Box::new(Expr::Var(rhs.to_string())),
                };
                self.bump();
                Ok(expr)
            }
            TokenKind::Ident(name) if name == "true" => {
                self.bump();
                Ok(Expr::Bool(true))
            }
            TokenKind::Ident(name) if name == "false" => {
                self.bump();
                Ok(Expr::Bool(false))
            }
            TokenKind::Ident(name) => {
                let name = name.clone();
                self.bump();
                if self.eat(&TokenKind::LParen) {
                    let mut args = Vec::new();
                    while self.peek().kind != TokenKind::RParen
                        && self.peek().kind != TokenKind::Eof
                    {
                        args.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RParen, "`)`")?;
                    Ok(Expr::Call { name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            other => self.err(format!("expected expression, got {other:?}")),
        }
    }
}

/// The named arguments of a section kind call or one of its nested calls.
/// Each must be named, read once, and known: `finish` refuses the rest.
struct KindArgs<'a> {
    call: &'a CallExpr,
    unread: BTreeMap<&'a str, &'a CallArgValue>,
}

impl<'a> KindArgs<'a> {
    fn new(call: &'a CallExpr) -> Result<Self, ParseError> {
        let mut unread = BTreeMap::new();
        for arg in &call.args {
            let Some(name) = arg.name.as_deref() else {
                return Err(ParseError {
                    span: call.span,
                    message: format!("`{}` takes named arguments only", call.name),
                });
            };
            if unread.insert(name, &arg.value).is_some() {
                return Err(ParseError {
                    span: call.span,
                    message: format!("`{}` repeats argument `{name}`", call.name),
                });
            }
        }
        Ok(Self { call, unread })
    }

    fn error(&self, message: String) -> ParseError {
        ParseError {
            span: self.call.span,
            message: format!("`{}` {message}", self.call.name),
        }
    }

    fn take(&mut self, key: &str) -> Result<&'a CallArgValue, ParseError> {
        self.unread
            .remove(key)
            .ok_or_else(|| self.error(format!("requires `{key}`")))
    }

    fn f64(&mut self, key: &str) -> Result<f64, ParseError> {
        match self.take(key)? {
            CallArgValue::Float(v) => Ok(*v),
            CallArgValue::Int(v) => Ok(*v as f64),
            _ => Err(self.error(format!("expects a number for `{key}`"))),
        }
    }

    fn optional_f64(&mut self, key: &str) -> Result<Option<f64>, ParseError> {
        if self.unread.contains_key(key) {
            self.f64(key).map(Some)
        } else {
            Ok(None)
        }
    }

    fn secs(&mut self, key: &str) -> Result<f64, ParseError> {
        match self.take(key)? {
            CallArgValue::DurationSecs(v) => Ok(*v),
            _ => Err(self.error(format!("expects a duration such as `1.5s` for `{key}`"))),
        }
    }

    fn u32(&mut self, key: &str) -> Result<u32, ParseError> {
        match self.take(key)? {
            CallArgValue::Int(v) => {
                u32::try_from(*v).map_err(|_| self.error(format!("`{key}` is out of range")))
            }
            _ => Err(self.error(format!("expects an integer for `{key}`"))),
        }
    }

    fn slash_id(&mut self, key: &str) -> Result<SlashId, ParseError> {
        match self.take(key)? {
            CallArgValue::SlashId(id) => Ok(id.clone()),
            _ => Err(self.error(format!("expects a slash id for `{key}`"))),
        }
    }

    fn str(&mut self, key: &str) -> Result<String, ParseError> {
        match self.take(key)? {
            CallArgValue::Str(value) => Ok(value.clone()),
            _ => Err(self.error(format!("expects a string for `{key}`"))),
        }
    }

    fn ident(&mut self, key: &str) -> Result<String, ParseError> {
        match self.take(key)? {
            CallArgValue::Ident(value) => Ok(value.clone()),
            _ => Err(self.error(format!("expects a name for `{key}`"))),
        }
    }

    /// A list of `name(...)` calls.
    fn calls(&mut self, key: &str, name: &str) -> Result<Vec<&'a CallExpr>, ParseError> {
        let CallArgValue::List(items) = self.take(key)? else {
            return Err(self.error(format!("expects a list of `{name}(...)` for `{key}`")));
        };
        items
            .iter()
            .map(|item| match item {
                CallArgValue::Call(call) if call.name == name => Ok(call),
                _ => Err(self.error(format!("expects a list of `{name}(...)` for `{key}`"))),
            })
            .collect()
    }

    /// `magazine = unlimited` or
    /// `magazine = limited(capacity = N, reload = none | batch(delay = .., amount = ..))`.
    fn magazine(&mut self) -> Result<Magazine, ParseError> {
        match self.take("magazine")? {
            CallArgValue::Ident(value) if value == "unlimited" => Ok(Magazine::Unlimited),
            CallArgValue::Call(limited) if limited.name == "limited" => {
                let mut limited = KindArgs::new(limited)?;
                let capacity = limited.u32("capacity")?;
                let reload = match limited.take("reload")? {
                    CallArgValue::Ident(value) if value == "none" => None,
                    CallArgValue::Call(batch) if batch.name == "batch" => {
                        let mut batch = KindArgs::new(batch)?;
                        let reload = BatchReload {
                            delay_secs: batch.secs("delay")?,
                            amount: batch.u32("amount")?,
                        };
                        batch.finish()?;
                        Some(reload)
                    }
                    _ => {
                        return Err(limited
                            .error("expects `none` or `batch(...)` for `reload`".to_string()))
                    }
                };
                limited.finish()?;
                Ok(Magazine::Limited { capacity, reload })
            }
            _ => {
                Err(self.error("expects `unlimited` or `limited(...)` for `magazine`".to_string()))
            }
        }
    }

    fn finish(self) -> Result<(), ParseError> {
        match self.unread.keys().next() {
            Some(key) => Err(self.error(format!("has unknown argument `{key}`"))),
            None => Ok(()),
        }
    }
}

fn call_f64(call: &CallExpr, key: &str, idx: usize) -> Result<f64, ParseError> {
    match call.arg(key, idx) {
        Some(CallArgValue::Float(v)) => Ok(*v),
        Some(CallArgValue::Int(v)) => Ok(*v as f64),
        _ => Err(ParseError {
            span: call.span,
            message: format!("`{}` expects numeric argument `{key}`", call.name),
        }),
    }
}

fn call_vec3(call: &CallExpr, key: &str, idx: usize) -> Result<[f64; 3], ParseError> {
    match call.arg(key, idx) {
        Some(CallArgValue::Vec3(v)) => Ok(*v),
        _ => Err(ParseError {
            span: call.span,
            message: format!("`{}` expects 3D vector argument `{key}`", call.name),
        }),
    }
}

/// A parenthesized value list: three numbers are a vector, anything else a
/// tuple.
fn tuple_value(items: Vec<CallArgValue>) -> CallArgValue {
    if let [x, y, z] = items.as_slice() {
        if let (Some(x), Some(y), Some(z)) = (number_of(x), number_of(y), number_of(z)) {
            return CallArgValue::Vec3([x, y, z]);
        }
    }
    CallArgValue::Tuple(items)
}

fn number_of(value: &CallArgValue) -> Option<f64> {
    match value {
        CallArgValue::Int(i) => Some(*i as f64),
        CallArgValue::Float(f) => Some(*f),
        _ => None,
    }
}
