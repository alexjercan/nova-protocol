//! Lower scenario-local calls into the typed scenario dispatcher.

use ast::CallArgValue::{
    self, Bool, Call, DurationSecs, Float, Ident, Int, SlashId, Str, Vec3 as Vector,
};
use nova_events::prelude::SPACESHIP_TYPE_NAME;
use nova_lang::{
    compile::is_scenario_engine_handler,
    value::{from_value, StructSurface, Surface, VariantSurface},
};
use nova_scenario::variables::{
    VariableConditionNode, VariableExpressionNode, VariableFactorNode, VariableLiteral,
    VariableTermNode,
};
use rand::{rngs::StdRng, SeedableRng};

use super::*;

/// What the `spawn_ship`, `spawn_station` and `spawn_asteroid` verbs read:
/// each lowers a `.nova` design into its spawn. Every other verb lowers from
/// the call alone.
pub(crate) struct Designs<'a> {
    pub(crate) world: &'a CompiledWorld,
    pub(crate) stations: &'a GameStationDesigns,
    pub(crate) cargo: &'a GameCargoTables,
    pub(crate) presentations: &'a Presentations<'a>,
}

pub(super) fn events(
    designs: Option<&Designs<'_>>,
    decl: &ast::ScenarioDecl,
) -> Result<Vec<ScenarioEventConfig>, String> {
    decl.handlers
        .iter()
        .filter(|handler| !is_scenario_engine_handler(handler))
        .map(|handler| lower(designs, Some(decl), handler))
        .collect()
}

/// Lowers a dispatched global handler with the scenario lowering. It belongs
/// to no scenario, so an action that reads its scenario fails here; the
/// compiler refuses those first.
pub(super) fn global_event(
    designs: &Designs<'_>,
    handler: &ast::EventHandler,
) -> Result<ScenarioEventConfig, String> {
    lower(Some(designs), None, handler)
        .map_err(|message| format!("global `on {}`: {message}", handler.event))
}

/// The `.nova` spelling of the scenario variants and structs whose authored
/// form is not their serde form, at every depth they are written (a
/// `sequence` step, a `conditional` filter, a spawn's section).
///
/// A section's hit point pool is written `integrity`, as in a `section`
/// declaration. Its serde name stays `health`: a save writes a frozen ship's
/// design with the serde names, so renaming the field would break saves.
pub(crate) const SCENARIO_SURFACE: &Surface = &Surface {
    variants: SCENARIO_VARIANTS,
    structs: &[
        StructSurface {
            struct_name: "BaseSectionConfig",
            renames: &[("health", "integrity")],
        },
        StructSurface {
            struct_name: "SectionConfigPatch",
            renames: &[("health", "integrity")],
        },
    ],
};

const SCENARIO_VARIANTS: &[VariantSurface] = &[
    VariantSurface {
        enum_name: "EventActionConfig",
        variant: "Objective",
        renames: &[("message", "text")],
        default_texts: &[],
        words: &[],
        durations: &[],
    },
    VariantSurface {
        enum_name: "EventActionConfig",
        variant: "Outcome",
        renames: &[("outcome", "kind"), ("auto_advance_secs", "auto_advance")],
        default_texts: &[],
        words: &[],
        durations: &["auto_advance_secs"],
    },
    VariantSurface {
        enum_name: "EventActionConfig",
        variant: "NarrativeCue",
        renames: &[],
        default_texts: &[("speaker", "")],
        words: &[],
        durations: &["dwell"],
    },
    VariantSurface {
        enum_name: "EventFilterConfig",
        variant: "Entity",
        renames: &[("type_name", "type"), ("other_type_name", "other_type")],
        default_texts: &[],
        words: &[
            ("type_name", "ship", SPACESHIP_TYPE_NAME),
            ("other_type_name", "ship", SPACESHIP_TYPE_NAME),
        ],
        durations: &[],
    },
];

/// A runtime value written as the `.nova` call its serde form is, in the
/// [`SCENARIO_SURFACE`] spelling ([`nova_lang::value`]).
pub(super) fn bridged<T: serde::de::DeserializeOwned>(call: &ast::CallExpr) -> Result<T, String> {
    from_value(&Call(call.clone()), SCENARIO_SURFACE)
        .map_err(|error| format!("{error} at {}", call.span))
}

fn lower(
    designs: Option<&Designs<'_>>,
    scenario: Option<&ast::ScenarioDecl>,
    handler: &ast::EventHandler,
) -> Result<ScenarioEventConfig, String> {
    let name = match handler.event.as_str() {
        "OnTimer" => EventConfig::OnTimerEnd,
        "OnAsteroidMined" => EventConfig::OnMined,
        event => EventConfig::ALL
            .into_iter()
            .find(|name| name.name() == event)
            .ok_or_else(|| format!("unsupported scenario event '{event}' at {}", handler.span))?,
    };
    Ok(ScenarioEventConfig {
        label: handler.label.clone(),
        position: handler.at.map(|[x, y]| Vec2::new(x as f32, y as f32)),
        name,
        once: handler.once.as_ref().map(|id| id.as_str().into()),
        filters: handler
            .filters
            .iter()
            .map(|call| filter(name, call))
            .collect::<Result<_, _>>()?,
        actions: handler
            .actions
            .iter()
            .map(|call| action(designs, scenario, call))
            .collect::<Result<_, _>>()?,
    })
}

fn filter(event: EventConfig, call: &ast::CallExpr) -> Result<EventFilterConfig, String> {
    match call.name.as_str() {
        "item" if event == EventConfig::OnItemUsed => payload_filter(call, "item"),
        "asteroid" if event == EventConfig::OnMined => payload_filter(call, "asteroid"),
        "id" => {
            let args = Args::new(call, &["id"])?;
            Ok(EventFilterConfig::Entity(EntityFilterConfig {
                id: Some(args.text("id")?.to_owned()),
                ..default()
            }))
        }
        "expr" if event == EventConfig::OnDamage => damage_filter(call),
        _ => bridged(call),
    }
}

/// A global `<field>(id = <design>)` filter: the payload's `<field>` equals
/// the design id. A payload without the field fails the filter closed.
fn payload_filter(call: &ast::CallExpr, field: &str) -> Result<EventFilterConfig, String> {
    let args = Args::new(call, &["id"])?;
    let id = args.slash("id")?;
    let term = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
    Ok(EventFilterConfig::Expression(ExpressionFilterConfig(
        VariableConditionNode::new_equals(
            term(VariableFactorNode::new_event_field(field)),
            term(VariableFactorNode::new_literal(VariableLiteral::String(
                id.to_string(),
            ))),
        ),
    )))
}

fn damage_filter(call: &ast::CallExpr) -> Result<EventFilterConfig, String> {
    use ast::BinaryOp;
    let args = Args::new(call, &["condition"])?;
    let Some(CallArgValue::Expr(expr)) = args.get("condition") else {
        return Err(args.bad(
            "condition",
            "a comparison between hp_fraction and a number in 0..=1",
        ));
    };
    let (op, limit) = hp_fraction_comparison(expr)
        .map_err(|why| format!("{} at {}: {why}", call.name, call.span))?;
    let term = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
    let lhs = term(VariableFactorNode::new_event_field("hp_fraction"));
    let rhs = term(VariableFactorNode::new_literal(VariableLiteral::Number(
        limit,
    )));
    let (condition, negate) = match op {
        BinaryOp::Lt | BinaryOp::Ge => (
            VariableConditionNode::new_less_than(lhs, rhs),
            op == BinaryOp::Ge,
        ),
        BinaryOp::Gt | BinaryOp::Le => (
            VariableConditionNode::new_greater_than(lhs, rhs),
            op == BinaryOp::Le,
        ),
        BinaryOp::Eq | BinaryOp::Ne => (
            VariableConditionNode::new_equals(lhs, rhs),
            op == BinaryOp::Ne,
        ),
        _ => unreachable!("hp_fraction_comparison returns only comparison operators"),
    };
    let filter = EventFilterConfig::Expression(ExpressionFilterConfig(condition));
    Ok(if negate {
        EventFilterConfig::Conditional(ConditionalFilterConfig::not(filter))
    } else {
        filter
    })
}

fn action(
    designs: Option<&Designs<'_>>,
    scenario: Option<&ast::ScenarioDecl>,
    call: &ast::CallExpr,
) -> Result<EventActionConfig, String> {
    let designs = || {
        designs.ok_or_else(|| {
            format!(
                "`{}` lowers a `.nova` design, which this lowering does not read, at {}",
                call.name, call.span
            )
        })
    };
    let (args, kind) = match call.name.as_str() {
        "spawn_light" => {
            let args = Args::new(call, &["id", "dir", "illuminance", "color", "shadows"])?;
            let dir = args
                .vector("dir")?
                .try_normalize()
                .ok_or_else(|| args.bad("dir", "a nonzero vector"))?;
            let color = args
                .optional_text("color")?
                .map(|hex| Srgba::hex(hex).map(Color::from))
                .transpose()
                .map_err(|_| args.bad("color", "an sRGB hex color"))?
                .unwrap_or(Color::WHITE);
            let shadows = match args.get("shadows") {
                None => true,
                Some(Bool(value)) => *value,
                _ => return Err(args.bad("shadows", "a boolean")),
            };
            return Ok(EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: base(
                        args.text("id")?,
                        Vec3::ZERO,
                        Quat::from_rotation_arc(Vec3::NEG_Z, dir),
                    ),
                    kind: ScenarioObjectKind::Light(LightConfig::Directional {
                        illuminance: args.optional_number("illuminance")?.unwrap_or(10000.0),
                        color,
                        shadows,
                        aim: None,
                    }),
                },
            ));
        }
        "spawn_ship" => {
            let args = Args::new(
                call,
                &["id", "ship", "style", "cargo", "controller", "pos", "rot"],
            )?;
            let Designs {
                world,
                cargo,
                presentations,
                ..
            } = designs()?;
            let id = args.slash("ship")?;
            let design = world
                .ships
                .get(id)
                .ok_or_else(|| args.unknown("ship", id))?;
            let controller = match args.get("controller") {
                Some(Ident(name)) if name == "player" => {
                    let sections = design
                        .sections
                        .iter()
                        .map(|placed| {
                            (
                                placed.id.as_str(),
                                section_class(&world.sections[&placed.section].kind),
                            )
                        })
                        .collect::<Vec<_>>();
                    if sections
                        .iter()
                        .filter(|(_, class)| *class == SectionClass::Mining)
                        .count()
                        > nova_ship::input::prelude::MINING_KEYS.len()
                    {
                        return Err(format!(
                            "ship '{id}' has more mining emitters than input keys"
                        ));
                    }
                    SpaceshipController::Player(PlayerControllerConfig {
                        input_mapping: section_start_bindings(sections.iter().copied()),
                        docked_at: None,
                    })
                }
                Some(Call(ai)) if ai.name == "ai" => {
                    let ai = Args::new(
                        ai,
                        &[
                            "engage_delay",
                            "detection_seconds",
                            "detection_cooldown_seconds",
                        ],
                    )?;
                    SpaceshipController::AI(AIControllerConfig {
                        engage_delay: ai.duration("engage_delay")?,
                        detection_seconds: ai.nonnegative_duration("detection_seconds")?,
                        detection_cooldown_seconds: ai
                            .nonnegative_duration("detection_cooldown_seconds")?,
                        ..default()
                    })
                }
                _ => return Err(args.bad("controller", "player or ai(...)")),
            };
            let design = hull(design, "ship", &presentations.ships)?;
            let look = look(world, &args)?;
            let (inventory, credits) = stock(cargo, scenario, &args, 0.0)?.0;
            (
                args,
                ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    section_damage: default(),
                    design: ShipDesignSource::Inline(design),
                    look,
                    controller,
                    inventory,
                    credits,
                    initial_velocity: default(),
                    allegiance: None,
                    capabilities: default(),
                    lootable: false,
                }),
            )
        }
        "spawn_station" => {
            let args = Args::new(call, &["id", "station", "style", "cargo", "pos", "rot"])?;
            let Designs {
                world,
                stations,
                cargo,
                ..
            } = designs()?;
            let id = args.slash("station")?;
            let design = stations
                .get_design(&id.as_str().into())
                .ok_or_else(|| args.unknown("station", id))?
                .design
                .clone();
            let look = look(world, &args)?;
            // `spawn_station` names no advancement: an authored station
            // stands at the bottom of the advancement range.
            let advancement = 0.0;
            let ((inventory, credits), table) = stock(cargo, scenario, &args, advancement)?;
            let market = table.map(|table| {
                AuthoredStationMarket(table.station_targets(&cargo.constants, advancement))
            });
            (
                args,
                ScenarioObjectKind::Station(StationConfig {
                    market,
                    design: StationDesignSource::Inline(design),
                    look,
                    advancement,
                    inventory,
                    credits,
                    allegiance: Allegiance::Neutral,
                    derelict: false,
                    initial_velocity: default(),
                }),
            )
        }
        "spawn_asteroid" => {
            let args = Args::new(call, &["id", "asteroid", "radius_m", "pos"])?;
            let Designs {
                world,
                presentations,
                ..
            } = designs()?;
            let id = args.slash("asteroid")?;
            let asteroid = world
                .asteroids
                .get(id)
                .ok_or_else(|| args.unknown("asteroid", id))?;
            // The projection refuses a `.nova` asteroid with no presentation
            // before it lowers a scenario.
            let presentation = presentations.asteroids[id.as_str()];
            let radius = args.number("radius_m")?;
            if radius <= 0.0 {
                return Err(args.bad("radius_m", "a positive radius in meters"));
            }
            let kind = asteroid.kind.as_str().into();
            if !is_asteroid_kind(&kind) {
                return Err(format!(
                    "unknown asteroid kind '{}' for '{id}' at {}",
                    asteroid.kind, call.span
                ));
            }
            (
                args,
                ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: AsteroidDesignId(id.to_string()),
                    radius: Meters(radius),
                    initial_velocity: default(),
                    kind,
                    texture: presentation.texture.clone(),
                    destroy_sound: presentation.destroy_sound.clone(),
                    lock_signature: None,
                    seed: None,
                }),
            )
        }
        "spawn_zone" => {
            let args = Args::new(call, &["id", "radius_m", "pos"])?;
            let id = args.text("id")?;
            let radius = args.number("radius_m")?;
            if radius <= 0.0 {
                return Err(args.bad("radius_m", "a positive radius in meters"));
            }
            return Ok(EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                id: id.to_owned(),
                name: id.to_owned(),
                position: Meters3(args.vector("pos")?),
                rotation: Quat::IDENTITY,
                radius: Meters(radius),
            }));
        }
        "start_timer" => {
            let args = Args::new(call, &["key", "duration"])?;
            let duration = args
                .duration("duration")?
                .ok_or_else(|| args.bad("duration", "a positive duration"))?;
            return Ok(EventActionConfig::TimerStart(TimerStartActionConfig {
                key: args.text("key")?.to_owned(),
                seconds: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(f64::from(duration))),
                )),
            }));
        }
        _ => return bridged(call),
    };
    // Euler rotations use degrees, in XYZ order. Positions remain in meters until spawn.
    let rotation = match args.get("rot") {
        None => Quat::IDENTITY,
        Some(_) => {
            let v = args.vector("rot")? * (std::f32::consts::PI / 180.0);
            Quat::from_euler(EulerRot::XYZ, v.x, v.y, v.z)
        }
    };
    Ok(EventActionConfig::SpawnScenarioObject(
        ScenarioObjectConfig {
            base: base(args.text("id")?, args.vector("pos")?, rotation),
            kind,
        },
    ))
}

fn base(id: &str, position: Vec3, rotation: Quat) -> BaseScenarioObjectConfig {
    BaseScenarioObjectConfig {
        id: id.to_owned(),
        name: id.to_owned(),
        position: Meters3(position),
        rotation,
    }
}

/// The spawn's look: the style it names, or the undressed hull when it names
/// none. A named style the compiled world lacks is an error.
fn look(world: &CompiledWorld, args: &Args<'_>) -> Result<ShipLook, String> {
    if args.get("style").is_none() {
        return Ok(ShipLook::default());
    }
    let id = args.slash("style")?;
    if !world.styles.contains(id) {
        return Err(args.unknown("style", id));
    }
    Ok(ShipLook::styled(id.to_string()))
}

fn stock<'a>(
    cargo: &'a GameCargoTables,
    scenario: Option<&ast::ScenarioDecl>,
    args: &Args<'_>,
    adv: f32,
) -> Result<((ShipInventoryStock, u32), Option<&'a CargoDesign>), String> {
    if args.get("cargo").is_none() {
        return Ok(default());
    }
    let id = args.slash("cargo")?;
    let table = cargo
        .get(&id.as_str().into())
        .ok_or_else(|| args.unknown("cargo", id))?;
    let scenario = scenario.ok_or_else(|| args.bad("cargo", "a scenario to seed the hold"))?;
    // Pin each authored initial hold, so the load gate checks exactly what spawns.
    let key = format!("{}/{}", scenario.id, args.text("id")?);
    let mut rng = StdRng::seed_from_u64(Fnv64::new().write(key.as_bytes()).finish());
    Ok((table.roll(&cargo.constants, adv, &mut rng), Some(table)))
}

struct Args<'a> {
    call: &'a ast::CallExpr,
    values: BTreeMap<&'a str, &'a CallArgValue>,
}

impl<'a> Args<'a> {
    fn new(call: &'a ast::CallExpr, keys: &'a [&str]) -> Result<Self, String> {
        let mut args = Self {
            call,
            values: BTreeMap::new(),
        };
        for (index, arg) in call.args.iter().enumerate() {
            let name = arg
                .name
                .as_deref()
                .or_else(|| keys.get(index).copied())
                .ok_or_else(|| args.bad("arguments", "no extra positional arguments"))?;
            if !keys.contains(&name) {
                return Err(args.bad(name, "a supported argument"));
            }
            if args.values.insert(name, &arg.value).is_some() {
                return Err(args.bad(name, "only one value"));
            }
        }
        Ok(args)
    }

    fn get(&self, key: &str) -> Option<&'a CallArgValue> {
        self.values.get(key).copied()
    }

    fn text(&self, key: &str) -> Result<&'a str, String> {
        match self.get(key) {
            Some(Str(value)) => Ok(value),
            _ => Err(self.bad(key, "a string")),
        }
    }

    fn optional_text(&self, key: &str) -> Result<Option<String>, String> {
        self.get(key)
            .map(|_| self.text(key).map(str::to_owned))
            .transpose()
    }

    fn slash(&self, key: &str) -> Result<&'a ast::SlashId, String> {
        match self.get(key) {
            Some(SlashId(id)) => Ok(id),
            _ => Err(self.bad(key, "a slash ID")),
        }
    }

    fn vector(&self, key: &str) -> Result<bevy::prelude::Vec3, String> {
        if let Some(Vector(array)) = self.get(key) {
            let value = vec3(*array);
            if value.is_finite() {
                return Ok(value);
            }
        }
        Err(self.bad(key, "a finite 3D vector"))
    }

    fn number(&self, key: &str) -> Result<f32, String> {
        let value = match self.get(key) {
            Some(Int(value)) => *value as f32,
            Some(Float(value)) => *value as f32,
            _ => return Err(self.bad(key, "a number")),
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(self.bad(key, "a finite number"))
        }
    }

    fn optional_number(&self, key: &str) -> Result<Option<f32>, String> {
        self.get(key).map(|_| self.number(key)).transpose()
    }

    fn nonnegative_duration(&self, key: &str) -> Result<Option<f32>, String> {
        let seconds = match self.get(key) {
            None => return Ok(None),
            Some(DurationSecs(seconds)) => *seconds as f32,
            _ => self.number(key)?,
        };
        if seconds.is_finite() && seconds >= 0.0 {
            Ok(Some(seconds))
        } else {
            Err(self.bad(key, "a finite, non-negative duration"))
        }
    }

    fn duration(&self, key: &str) -> Result<Option<f32>, String> {
        match self.get(key) {
            None => Ok(None),
            Some(DurationSecs(seconds))
                if (*seconds as f32).is_finite() && *seconds as f32 > 0.0 =>
            {
                Ok(Some(*seconds as f32))
            }
            _ => Err(self.bad(key, "a positive duration")),
        }
    }

    fn bad(&self, key: &str, expected: &str) -> String {
        format!(
            "{} at {}: '{key}' requires {expected}",
            self.call.name, self.call.span
        )
    }

    fn unknown(&self, key: &str, id: &ast::SlashId) -> String {
        format!(
            "{} at {}: unknown {key} '{id}'",
            self.call.name, self.call.span
        )
    }
}
