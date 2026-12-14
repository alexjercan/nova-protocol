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
                "consts" => Decl::Consts(self.parse_consts()?),
                "hull_repair" => Decl::HullRepair(self.parse_hull_repair(sp)?),
                "item" => Decl::Item(self.parse_item(sp)?),
                "section" => Decl::Section(self.parse_section(sp)?),
                "recipe" => Decl::Recipe(self.parse_recipe(sp)?),
                "research" => Decl::Research(self.parse_research(sp)?),
                "cargo" => Decl::Cargo(self.parse_cargo_decl(sp)?),
                "asteroid" => Decl::Asteroid(self.parse_asteroid(sp)?),
                "on" => Decl::GlobalEvent(self.parse_event_handler(sp)?),
                "style" => Decl::Style(self.parse_style(sp)?),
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

    fn parse_consts(&mut self) -> Result<ConstsDecl, ParseError> {
        let (group, sp) = self.expect_ident("consts group (`pricing`, `salvage`, `cargo`)")?;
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
        let mut mass_g = None;
        let mut target_price_cr = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("item field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "description" => description = Some(self.expect_str()?),
                "mass_g" => mass_g = Some(self.expect_u64()?),
                "target_price_cr" => target_price_cr = Some(self.expect_u64()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `item` field `{other}` (items carry only name, description, mass_g, target_price_cr)"),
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
        let mut collider = ColliderShape::Cuboid([1.0, 1.0, 1.0]);
        let mut link_points = LinkPointsSpec::Sockets(Vec::new());
        let mut render_mesh = None;
        let mut destroy_sound = None;
        let mut strip_yield = None;
        let mut strip_keep = None;
        let mut kind = None;

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("section field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
                "description" => description = Some(self.expect_str()?),
                "health" => health = Some(self.expect_f64()?),
                "density" => density = Some(self.expect_f64()?),
                "collider" => collider = self.parse_collider()?,
                "link_points" => link_points = self.parse_link_points()?,
                "render_mesh" => render_mesh = Some(self.expect_str()?),
                "destroy_sound" => destroy_sound = Some(self.expect_str()?),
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
                message: "`section` requires `health`".to_string(),
            })?,
            density: density.ok_or_else(|| ParseError {
                span,
                message: "`section` requires `density`".to_string(),
            })?,
            collider,
            link_points,
            render_mesh,
            destroy_sound,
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
            let pos = call_vec3(&call, "pos", 0)?;
            let normal = call_vec3(&call, "normal", 1)?;
            sockets.push(LinkSocket { pos, normal });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(LinkPointsSpec::Sockets(sockets))
    }

    fn parse_section_kind(&mut self) -> Result<SectionKind, ParseError> {
        let call = self.parse_call_expr()?;
        match call.name.as_str() {
            "hull" => Ok(SectionKind::Hull),
            "thruster" => Ok(SectionKind::Thruster {
                magnitude: call_f64(&call, "magnitude", 0)?,
            }),
            "controller" => Ok(SectionKind::Controller {
                torque: call_f64(&call, "torque", 0)?,
            }),
            "turret" => Ok(SectionKind::Turret {
                ammo: call_slash_id(&call, "ammo", 0)?,
                rpm: call_u32(&call, "rpm", 1)?,
                range_m: call_f64(&call, "range_m", 2)?,
            }),
            "torpedo" => Ok(SectionKind::Torpedo {
                ammo: call_slash_id(&call, "ammo", 0)?,
                range_m: call_f64(&call, "range_m", 1)?,
            }),
            "railgun" => Ok(SectionKind::Railgun {
                ammo: call_slash_id(&call, "ammo", 0)?,
                speed_mps: call_f64(&call, "speed_mps", 1)?,
            }),
            "docking" => Ok(SectionKind::Docking {
                capture_radius_m: call_f64(&call, "capture_radius_m", 0)?,
            }),
            "cargo_intake" => Ok(SectionKind::CargoIntake {
                reach_m: call_f64(&call, "reach_m", 0)?,
            }),
            "mining" => Ok(SectionKind::Mining {
                range_m: call_f64(&call, "range_m", 0)?,
            }),
            other => Err(ParseError {
                span: call.span,
                message: format!("unknown section kind `{other}`"),
            }),
        }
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
        let mut texture = None;
        let mut destroy_sound = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("asteroid field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "kind" => kind = Some(self.expect_ident("asteroid kind")?.0),
                "texture" => texture = Some(self.expect_str()?),
                "destroy_sound" => destroy_sound = Some(self.expect_str()?),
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
            texture: texture.ok_or_else(|| ParseError {
                span,
                message: "`asteroid` requires `texture`".to_string(),
            })?,
            destroy_sound,
            span,
        })
    }

    fn parse_event_handler(&mut self, span: Span) -> Result<EventHandler, ParseError> {
        let (event, _) = self.expect_ident("event name (e.g. `OnStart`, `OnItemUsed`)")?;
        let once = if self.peek_keyword("once") {
            self.bump();
            true
        } else {
            false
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
            filters,
            actions,
            span,
        })
    }

    fn parse_style(&mut self, span: Span) -> Result<StyleDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut top = None;
        let mut wall = None;
        let mut fixtures = Vec::new();
        let mut greeble_rules = BTreeMap::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("style field")?;
            match field.as_str() {
                "name" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    name = Some(self.expect_str()?);
                }
                "palette" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (side, ssp) = self.expect_ident("palette surface (`top` or `wall`)")?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        let finish = self.parse_surface_finish()?;
                        match side.as_str() {
                            "top" => top = Some(finish),
                            "wall" => wall = Some(finish),
                            other => {
                                return Err(ParseError {
                                    span: ssp,
                                    message: format!("unknown palette surface `{other}`"),
                                });
                            }
                        }
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                "fixtures" => {
                    self.expect(&TokenKind::Eq, "`=`")?;
                    self.expect(&TokenKind::LBracket, "`[`")?;
                    while self.peek().kind != TokenKind::RBracket
                        && self.peek().kind != TokenKind::Eof
                    {
                        fixtures.push(self.parse_style_fixture()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    self.expect(&TokenKind::RBracket, "`]`")?;
                }
                "greeble_rules" => {
                    self.expect(&TokenKind::LBrace, "`{`")?;
                    while self.peek().kind != TokenKind::RBrace
                        && self.peek().kind != TokenKind::Eof
                    {
                        let (rule_id, _) = self.expect_ident("greeble rule id")?;
                        self.expect(&TokenKind::Eq, "`=`")?;
                        greeble_rules.insert(rule_id, self.parse_greeble_rule()?);
                        self.eat_comma();
                    }
                    self.expect(&TokenKind::RBrace, "`}`")?;
                }
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown `style` field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(StyleDecl {
            id,
            name: name.ok_or_else(|| ParseError {
                span,
                message: "`style` requires `name`".to_string(),
            })?,
            top: top.ok_or_else(|| ParseError {
                span,
                message: "`style` requires `palette.top`".to_string(),
            })?,
            wall: wall.ok_or_else(|| ParseError {
                span,
                message: "`style` requires `palette.wall`".to_string(),
            })?,
            fixtures,
            greeble_rules,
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

    fn parse_style_fixture(&mut self) -> Result<StyleFixture, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut id = None;
        let mut model = None;
        let mut health = None;
        let mut collider = None;
        let mut tint = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("fixture field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "id" => id = Some(self.expect_str()?),
                "model" => model = Some(self.expect_str()?),
                "health" => health = Some(self.expect_f64()?),
                "collider" => collider = Some(self.expect_vec3()?),
                "tint" => tint = Some(self.expect_ident("tint mode (`hull` or `baked`)")?.0),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown fixture field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(StyleFixture {
            id: id.ok_or_else(|| ParseError {
                span: sp,
                message: "fixture requires `id`".to_string(),
            })?,
            model: model.ok_or_else(|| ParseError {
                span: sp,
                message: "fixture requires `model`".to_string(),
            })?,
            health: health.ok_or_else(|| ParseError {
                span: sp,
                message: "fixture requires `health`".to_string(),
            })?,
            collider: collider.ok_or_else(|| ParseError {
                span: sp,
                message: "fixture requires `collider`".to_string(),
            })?,
            tint: tint.ok_or_else(|| ParseError {
                span: sp,
                message: "fixture requires `tint`".to_string(),
            })?,
        })
    }

    fn parse_greeble_rule(&mut self) -> Result<GreebleRule, ParseError> {
        let sp = self.expect(&TokenKind::LBrace, "`{`")?;
        let mut fixture = None;
        let mut weight = None;
        let mut max_count = None;
        let mut min_spacing = None;
        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("greeble rule field")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "fixture" => fixture = Some(self.expect_str()?),
                "weight" => weight = Some(self.expect_f64()?),
                "max_count" => max_count = Some(self.expect_u32()?),
                "min_spacing" => min_spacing = Some(self.expect_u32()?),
                other => {
                    return Err(ParseError {
                        span: fsp,
                        message: format!("unknown greeble rule field `{other}`"),
                    });
                }
            }
            self.eat_comma();
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(GreebleRule {
            fixture,
            weight: weight.ok_or_else(|| ParseError {
                span: sp,
                message: "greeble rule requires `weight`".to_string(),
            })?,
            max_count,
            min_spacing,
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
        let mut sections = Vec::new();

        while self.peek().kind != TokenKind::RBrace && self.peek().kind != TokenKind::Eof {
            let (field, fsp) = self.expect_ident("blueprint field (`name`, `sections`)")?;
            self.expect(&TokenKind::Eq, "`=`")?;
            match field.as_str() {
                "name" => name = Some(self.expect_str()?),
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
                            "unknown blueprint field `{other}` (`ship` and `station` are pure blueprints carrying only `name` and `sections`)"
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

    fn parse_job(&mut self, span: Span) -> Result<JobDecl, ParseError> {
        let id = self.expect_slash_id()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut name = None;
        let mut kind = None;
        let mut weight = None;
        let mut player_filter = None;
        let mut items = Vec::new();
        let mut qty = None;
        let mut targets = Vec::new();
        let mut count = None;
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
                "qty" => qty = Some(self.expect_int_range()?),
                "targets" => targets = self.expect_slash_id_list()?,
                "count" => count = Some(self.expect_u64()?),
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
            qty,
            targets,
            count,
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
                        let count = self.expect_u64()?;
                        self.expect_keyword("x")?;
                        let job = self.expect_slash_id()?;
                        steps.push(GoalStep { count, job });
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
            TokenKind::LParen => Ok(CallArgValue::Vec3(self.expect_vec3()?)),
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

fn call_u32(call: &CallExpr, key: &str, idx: usize) -> Result<u32, ParseError> {
    match call.arg(key, idx) {
        Some(CallArgValue::Int(v)) if *v >= 0 => u32::try_from(*v).map_err(|_| ParseError {
            span: call.span,
            message: format!("`{}` argument `{key}` overflows u32", call.name),
        }),
        _ => Err(ParseError {
            span: call.span,
            message: format!("`{}` expects integer argument `{key}`", call.name),
        }),
    }
}

fn call_slash_id(call: &CallExpr, key: &str, idx: usize) -> Result<SlashId, ParseError> {
    match call.arg(key, idx) {
        Some(CallArgValue::SlashId(id)) => Ok(id.clone()),
        _ => Err(ParseError {
            span: call.span,
            message: format!("`{}` expects slash id argument `{key}`", call.name),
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
