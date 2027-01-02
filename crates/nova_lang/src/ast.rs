//! Strongly-typed AST for `.nova` modding files (v5 specification).

use std::{borrow::Borrow, collections::BTreeMap, fmt};

use crate::lexer::Span;

/// A slash-namespaced identifier (`<namespace>/<name>`, e.g. `base/iron_plate`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SlashId(pub String);

impl SlashId {
    /// Creates a new [`SlashId`] without validation (parser/constructor guarantees shape).
    pub fn new(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// Returns the raw `<namespace>/<name>` string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns `(namespace, local_name)` if this id contains a `/`.
    pub fn split(&self) -> Option<(&str, &str)> {
        self.0.split_once('/')
    }

    /// Returns the namespace prefix before `/`.
    pub fn namespace(&self) -> &str {
        self.split().map(|(ns, _)| ns).unwrap_or("")
    }
}

impl Borrow<str> for SlashId {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for SlashId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Wildcard pattern used by section-targeted bindings such as `hull_repair`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum IdPattern {
    /// Global fallback wildcard `*`.
    Any,
    /// Namespace wildcard `<mod>/*`.
    Namespace(String),
    /// Exact slash-namespaced identifier `<mod>/<name>`.
    Exact(SlashId),
}

impl IdPattern {
    /// Returns true if this pattern matches `id`.
    pub fn matches(&self, id: &SlashId) -> bool {
        match self {
            IdPattern::Any => true,
            IdPattern::Namespace(ns) => id.namespace() == ns,
            IdPattern::Exact(exact) => exact == id,
        }
    }

    /// Specificity rank: exact (2) > namespace wildcard (1) > global wildcard (0).
    pub fn specificity(&self) -> u8 {
        match self {
            IdPattern::Any => 0,
            IdPattern::Namespace(_) => 1,
            IdPattern::Exact(_) => 2,
        }
    }
}

impl fmt::Display for IdPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IdPattern::Any => f.write_str("*"),
            IdPattern::Namespace(ns) => write!(f, "{ns}/*"),
            IdPattern::Exact(id) => write!(f, "{id}"),
        }
    }
}

/// An inclusive integer range (`min..max`) or exact integer (`n` represented as `n..=n`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IntRange {
    /// Minimum inclusive bound.
    pub min: u64,
    /// Maximum inclusive bound.
    pub max: u64,
}

impl IntRange {
    /// Exact value range `v..=v`.
    pub fn exact(v: u64) -> Self {
        Self { min: v, max: v }
    }

    /// Midpoint used as equilibrium scarcity baseline `T` for station cargo.
    pub fn midpoint(&self) -> f64 {
        (self.min as f64 + self.max as f64) * 0.5
    }
}

/// An inclusive floating-point range (`min..max`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FloatRange {
    /// Lower inclusive bound.
    pub min: f64,
    /// Upper inclusive bound.
    pub max: f64,
}

/// Pure arithmetic / comparison expression AST used for `repeat_scale`, `reward_cr`,
/// `credits_adv_scale`, `item_qty_adv_scale`, and event `expr(...)` filters.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Expr {
    /// Numeric literal.
    Number(f64),
    /// Boolean literal (`true`, `false`), used in event filter expressions.
    Bool(bool),
    /// String literal (`"Lost"`), used in event filter expressions.
    Str(String),
    /// Named variable (`level`, `adv`, `qty`, `item_ask_cr`, `hp_fraction`, ...).
    Var(String),
    /// Unary negation (`-x`).
    Neg(Box<Expr>),
    /// Binary operator (`+`, `-`, `*`, `/`, `^`, `==`, `!=`, `<`, `<=`, `>`, `>=`).
    Binary {
        /// Left operand.
        lhs: Box<Expr>,
        /// Operator.
        op: BinaryOp,
        /// Right operand.
        rhs: Box<Expr>,
    },
    /// Pure function call (`ceil(...)`, `floor(...)`, `round(...)`, `min(...)`, `max(...)`, `clamp(...)`, `lerp(...)`).
    Call {
        /// Function name.
        name: String,
        /// Positional arguments.
        args: Vec<Expr>,
    },
}

/// Binary operators supported in [`Expr`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `^` (exponentiation)
    Pow,
    /// `==`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
}

/// Generic argument value for effect/action/filter calls.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CallArgValue {
    /// Slash ID reference (`base/iron_plate`).
    SlashId(SlashId),
    /// Bare identifier or dot path (`most_damaged`, `entity.cargo`, `victory`).
    Ident(String),
    /// String literal (`"raider_1"`).
    Str(String),
    /// Integer literal.
    Int(i64),
    /// Float literal.
    Float(f64),
    /// Duration literal in seconds.
    DurationSecs(f64),
    /// Percentage literal (signed raw percent, e.g. `-10.0` or `15.0`).
    Percent(f64),
    /// Boolean literal.
    Bool(bool),
    /// 3D vector `(x, y, z)`.
    Vec3([f64; 3]),
    /// Tuple `(a, b)` of any shape but three numbers, which is a
    /// [`Vec3`](Self::Vec3).
    Tuple(Vec<CallArgValue>),
    /// List of argument values.
    List(Vec<CallArgValue>),
    /// Record `{ name = value, "key" = value }`: the fields of a struct or
    /// the entries of a map, in written order, each key once.
    Record(Vec<(String, CallArgValue)>),
    /// Nested call (`ai(engage_delay = 6s)`).
    Call(CallExpr),
    /// Nested arithmetic/comparison expression (used inside `expr(...)`).
    Expr(Expr),
}

/// Positional or named argument in a [`CallExpr`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CallArg {
    /// Optional parameter name (`id = ...`).
    pub name: Option<String>,
    /// Argument value.
    pub value: CallArgValue,
}

/// A typed call expression (`unlock_recipe(base/steel)`, `spawn_ship(id = "raider_1", ...)`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CallExpr {
    /// Callee name.
    pub name: String,
    /// Positional and named arguments.
    pub args: Vec<CallArg>,
    /// Source span.
    pub span: Span,
}

impl CallExpr {
    /// Returns the first positional argument or the named argument matching `key`.
    pub fn arg(&self, key: &str, positional_idx: usize) -> Option<&CallArgValue> {
        self.args
            .iter()
            .find(|a| a.name.as_deref() == Some(key))
            .or_else(|| self.args.get(positional_idx).filter(|a| a.name.is_none()))
            .map(|a| &a.value)
    }
}

/// A parsed `.nova` source file.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NovaFile {
    /// Optional `mod "<namespace>"` header. When present it must name the
    /// package that loads the file.
    pub mod_header: Option<ModHeader>,
    /// Ordered top-level declarations.
    pub decls: Vec<Decl>,
}

/// The `mod "<namespace>"` header of a `.nova` file.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ModHeader {
    /// Authored mod namespace.
    pub name: String,
    /// Header span, for diagnostics.
    pub span: Span,
}

/// Every top-level declaration kind in `.nova`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Decl {
    /// `consts pricing { ... }`, `consts salvage { ... }`, `consts cargo { ... }`,
    /// `consts refurbishment { ... }`.
    Consts(ConstsDecl),
    /// `hull_repair <pattern> { ... }`.
    HullRepair(HullRepairDecl),
    /// Pure cargo item.
    Item(ItemDecl),
    /// 3D ship/station section module.
    Section(SectionDecl),
    /// Standalone crafting or assembly recipe.
    Recipe(RecipeDecl),
    /// Progression research node with parallel pack costs.
    Research(ResearchDecl),
    /// Unified single-list cargo table (`items + credits`).
    Cargo(CargoDecl),
    /// Asteroid rock gameplay definition.
    Asteroid(AsteroidDecl),
    /// Root `world { on <Event> ... }` block, in declaration order.
    World(Vec<EventHandler>),
    /// World generator profile for civilizations.
    FactionProfile(FactionProfileDecl),
    /// Pure 3D ship blueprint (`name` + `sections`).
    Ship(HullBlueprintDecl),
    /// Pure 3D station blueprint (`name` + `sections`).
    Station(HullBlueprintDecl),
    /// Station board / milestone job with formula reward.
    Job(JobDecl),
    /// New Game starter role.
    StartRole(StartRoleDecl),
    /// Open-world encounter director entry.
    Encounter(EncounterDecl),
    /// Scripted scenario mission / backdrop / lesson.
    Scenario(ScenarioDecl),
}

/// Domain-split constants declaration.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ConstsDecl {
    /// `consts pricing { ... }`
    Pricing(PricingConsts),
    /// `consts salvage { ... }`
    Salvage(SalvageConsts),
    /// `consts cargo { ... }`
    Cargo(CargoConsts),
    /// `consts refurbishment { ... }`
    Refurbishment(RefurbishmentConsts),
}

/// Pricing and scarcity constants (`consts pricing`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PricingConsts {
    /// Credits added per second of recipe duration when deriving omitted prices.
    pub labor_rate_per_sec: f64,
    /// Total fractional bid/ask spread (e.g. `0.08` -> +4% ask / -4% bid).
    pub bid_ask_spread: f64,
    /// Scarcity curve exponent alpha.
    pub scarcity_curve: f64,
    /// Smoothing buffer fraction `s` (`k = s * T`) preventing zero-stock singularities.
    pub empty_stock_buffer: f64,
    /// Clamped multiplier bounds (`min..max`).
    pub price_mult_range: FloatRange,
}

impl Default for PricingConsts {
    fn default() -> Self {
        Self {
            labor_rate_per_sec: 0.5,
            bid_ask_spread: 0.08,
            scarcity_curve: 0.8,
            empty_stock_buffer: 0.25,
            price_mult_range: FloatRange { min: 0.4, max: 2.5 },
        }
    }
}

/// Salvage constants (`consts salvage`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SalvageConsts {
    /// Default fraction of recipe inputs returned when stripping a full-health section.
    pub default_strip_yield: f64,
}

impl Default for SalvageConsts {
    fn default() -> Self {
        Self {
            default_strip_yield: 0.5,
        }
    }
}

/// Cargo capacity & advancement scaling constants (`consts cargo`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CargoConsts {
    /// Cargo mass capacity (grams) per hull section.
    pub hull_section_cargo_g: u64,
    /// Maximum mass (grams) of a single cargo canister.
    pub canister_max_mass_g: u64,
    /// Formula over `adv` (`0.0..=1.0`) scaling rolled cargo credits.
    pub credits_adv_scale: Expr,
    /// Formula over `adv` (`0.0..=1.0`) scaling rolled cargo item quantities.
    pub item_qty_adv_scale: Expr,
}

impl Default for CargoConsts {
    fn default() -> Self {
        Self {
            hull_section_cargo_g: 100_000,
            canister_max_mass_g: 1_000_000,
            credits_adv_scale: Expr::Binary {
                lhs: Box::new(Expr::Number(1.0)),
                op: BinaryOp::Add,
                rhs: Box::new(Expr::Binary {
                    lhs: Box::new(Expr::Number(3.0)),
                    op: BinaryOp::Mul,
                    rhs: Box::new(Expr::Var("adv".to_string())),
                }),
            },
            item_qty_adv_scale: Expr::Binary {
                lhs: Box::new(Expr::Number(1.0)),
                op: BinaryOp::Add,
                rhs: Box::new(Expr::Binary {
                    lhs: Box::new(Expr::Number(1.0)),
                    op: BinaryOp::Mul,
                    rhs: Box::new(Expr::Var("adv".to_string())),
                }),
            },
        }
    }
}

/// Refurbishment commissioning parts (`consts refurbishment`). It has no
/// default: a world that declares none offers no refurbishment.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RefurbishmentConsts {
    /// The fewest item units a ship's refurbishment takes. A smaller real
    /// repair is topped up from `ship_basket`.
    pub ship_min_units: u32,
    /// The parts that top up a ship's refurbishment, one each in turn.
    pub ship_basket: Vec<SlashId>,
    /// The one part an intact station takes to commission.
    pub station_part: SlashId,
    /// Source span.
    pub span: Span,
}

/// Wildcard-capable Hull pane repair rule (`hull_repair *` or `hull_repair <section>`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HullRepairDecl {
    /// Target section pattern (`*`, `mod/*`, or exact `mod/section`).
    pub target: IdPattern,
    /// Item consumed per repair action.
    pub item: SlashId,
    /// Hit points restored per repair action.
    pub health: f64,
    /// Duration in seconds.
    pub duration_secs: f64,
    /// Source span.
    pub span: Span,
}

/// Pure cargo item definition (no stack, no consumable, no acquisition flags).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ItemDecl {
    /// Slash-namespaced item ID.
    pub id: SlashId,
    /// Player-facing name.
    pub name: String,
    /// Player-facing description.
    pub description: String,
    /// The item's role in markets, holds and panes.
    pub category: ItemCategoryType,
    /// Mass of one unit in grams (`1..=canister_max_mass_g`).
    pub mass_g: u64,
    /// Optional desired equilibrium credit price at 100% station stock.
    /// With no price, an item made by one single-output recipe takes a
    /// derived anchor. Compile refuses an item that resolves neither.
    pub target_price_cr: Option<u64>,
    /// Source span.
    pub span: Span,
}

/// The role of an [`ItemDecl`] (`category = <name>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ItemCategoryType {
    /// `raw`: mined ore and ice.
    Raw,
    /// `material`: refined stock.
    Material,
    /// `repair`: hull repair stock.
    Repair,
    /// `ammo`: weapon reload stock.
    Ammo,
    /// `medical`: medical supplies.
    Medical,
    /// `food`: crew supplies.
    Food,
    /// `parts`: assembled components.
    Parts,
    /// `contraband`: a lawful market neither buys nor sells it.
    Contraband,
    /// `research`: a research pack a research node spends.
    Research,
}

impl ItemCategoryType {
    /// Every category, in authoring order.
    pub const ALL: [Self; 9] = [
        Self::Raw,
        Self::Material,
        Self::Repair,
        Self::Ammo,
        Self::Medical,
        Self::Food,
        Self::Parts,
        Self::Contraband,
        Self::Research,
    ];

    /// The `.nova` keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Material => "material",
            Self::Repair => "repair",
            Self::Ammo => "ammo",
            Self::Medical => "medical",
            Self::Food => "food",
            Self::Parts => "parts",
            Self::Contraband => "contraband",
            Self::Research => "research",
        }
    }

    /// The category a `.nova` keyword names.
    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.keyword() == keyword)
    }
}

/// Physics collider shape for a 3D [`SectionDecl`] (in build cells; 1 cell = 10 m).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ColliderShape {
    /// Axis-aligned box `(x, y, z)` in cells.
    Cuboid([f64; 3]),
    /// Sphere with `radius` in cells.
    Sphere(f64),
    /// Capsule along local Y.
    Capsule {
        /// Radius in cells.
        radius: f64,
        /// Length in cells.
        length: f64,
    },
    /// Cylinder along local Y.
    Cylinder {
        /// Radius in cells.
        radius: f64,
        /// Height in cells.
        height: f64,
    },
}

/// Structural mounting socket on a 3D [`SectionDecl`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LinkSocket {
    /// Socket id, unique in its section. Ship parts and the editor name the
    /// socket by it.
    pub id: String,
    /// Local cell position `(x, y, z)`.
    pub pos: [f64; 3],
    /// Outward unit normal `(nx, ny, nz)`.
    pub normal: [f64; 3],
}

/// Link-point specification on a [`SectionDecl`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LinkPointsSpec {
    /// Explicit list of sockets.
    Sockets(Vec<LinkSocket>),
    /// Shorthand `all_six_faces()` for a unit cube hull block.
    AllSixFaces,
}

/// Closed set of Nova's nine section functional kinds and their gameplay.
///
/// Every field is required. A section's art, sounds and turret rig are RON
/// `SectionPresentation` content of the same id.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionKind {
    /// Cargo-bearing structural hull block.
    Hull,
    /// Main-drive thruster.
    Thruster {
        /// Thrust force, in the engine's force units.
        magnitude: f64,
    },
    /// Flight computer & reaction wheel.
    Controller {
        /// Attitude torque, in the engine's torque units.
        torque: f64,
        /// Seconds the hull trails a moving steering command.
        steering_lag_secs: f64,
    },
    /// Autocannon / point-defense turret.
    Turret {
        /// Ammo item ID.
        ammo: SlashId,
        /// Round speed in m/s.
        muzzle_speed_mps: f64,
        /// Round range in meters; the round lives `range_m / muzzle_speed_mps`.
        range_m: f64,
        /// Damage per round.
        damage: f64,
        /// How a round deals its damage.
        damage_type: BulletDamageType,
        /// Rounds the turret holds and how it reloads.
        magazine: Magazine,
        /// Speed and arc of each rotating rig joint, by presentation role.
        pivots: Vec<TurretPivotDecl>,
        /// Cadence of each fire point, by presentation muzzle id.
        muzzles: Vec<TurretMuzzleDecl>,
    },
    /// Torpedo launch bay.
    Torpedo {
        /// Torpedo ammo item ID.
        ammo: SlashId,
        /// Launches per minute.
        rpm: f64,
        /// Speed a torpedo leaves the bay at, in m/s.
        launch_speed_mps: f64,
        /// Seconds before expiry, including the cold coast and powered flight.
        lifetime_secs: f64,
        /// Full-thrust acceleration in meters per second squared.
        acceleration_mps2: f64,
        /// Fuel in seconds of full-throttle burn.
        burn_secs: f64,
        /// Seconds before the warhead arms.
        arm_secs: f64,
        /// Distance from the bay before the warhead arms, in meters.
        arm_distance_m: f64,
        /// Seconds before the motor lights.
        ignition_delay_secs: f64,
        /// Gain for correcting the predicted sideways miss.
        nav_constant: f64,
        /// Blast radius in meters.
        blast_radius_m: f64,
        /// Blast damage.
        blast_damage: f64,
        /// Torpedo hit points.
        health: f64,
        /// Weave half-angle in degrees. `0` flies straight.
        weave_angle_deg: f64,
        /// Weave turn rate in degrees per second.
        weave_rate_deg_s: f64,
        /// Torpedoes the bay holds and how it reloads.
        magazine: Magazine,
    },
    /// Spinal railgun.
    Railgun {
        /// Slug ammo item ID.
        ammo: SlashId,
        /// Seconds of charge before the shot.
        charge_secs: f64,
        /// Slug speed in m/s.
        speed_mps: f64,
        /// Slug range in meters; a slug lives `range_m / speed_mps`.
        range_m: f64,
        /// Damage per slug.
        damage: f64,
        /// Pierce budget, in layer max health.
        power: f64,
        /// Rake radius in meters. `None` rakes nothing beside the line.
        rake_radius_m: Option<f64>,
        /// Recoil impulse, in the engine's impulse units.
        recoil: f64,
        /// Slugs the railgun holds and how it reloads.
        magazine: Magazine,
    },
    /// Ship/station clamping docking collar.
    Docking {
        /// Capture distance in meters.
        capture_radius_m: f64,
        /// Capture angle off opposed, in degrees.
        capture_angle_deg: f64,
        /// Fastest relative speed that captures, in m/s.
        max_speed_mps: f64,
        /// Fastest relative spin that captures, in degrees per second.
        max_angular_speed_deg_s: f64,
    },
    /// Canister scoop and jettison bay.
    CargoIntake {
        /// Pull range in meters.
        reach_m: f64,
        /// Pull speed in m/s.
        pull_speed_mps: f64,
        /// Gap at which a canister is taken in, in meters.
        capture_gap_m: f64,
        /// Aperture width in meters.
        aperture_width_m: f64,
        /// Aperture height in meters.
        aperture_height_m: f64,
        /// Jettison speed in m/s.
        eject_speed_mps: f64,
    },
    /// Asteroid mining beam.
    Mining {
        /// Beam range in meters.
        range_m: f64,
        /// Seconds between pulses.
        pulse_interval_secs: f64,
        /// Carve sphere radius, in cells of the rock's field.
        carve_radius_cells: f64,
    },
}

impl SectionKind {
    /// The `.nova` keyword of this kind.
    pub fn keyword(&self) -> &'static str {
        match self {
            Self::Hull => "hull",
            Self::Thruster { .. } => "thruster",
            Self::Controller { .. } => "controller",
            Self::Turret { .. } => "turret",
            Self::Torpedo { .. } => "torpedo",
            Self::Railgun { .. } => "railgun",
            Self::Docking { .. } => "docking",
            Self::CargoIntake { .. } => "cargo_intake",
            Self::Mining { .. } => "mining",
        }
    }
}

/// How a turret round deals its damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BulletDamageType {
    /// `kinetic`: high per hit, ends in what it cannot kill.
    Kinetic,
    /// `pierce`: lower per hit, dealt to every layer crossed.
    Pierce,
}

/// A weapon magazine (`unlimited` or `limited(capacity = N, reload = ...)`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Magazine {
    /// Fires without limit and never reloads.
    Unlimited,
    /// Holds `capacity` rounds.
    Limited {
        /// Rounds held.
        capacity: u32,
        /// The batch reload. `None` (`reload = none`) never reloads.
        reload: Option<BatchReload>,
    },
}

/// A batch reload (`batch(delay = 4s, amount = 50)`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BatchReload {
    /// Seconds per batch.
    pub delay_secs: f64,
    /// Rounds per batch.
    pub amount: u32,
}

/// A rotating turret joint's tuning (`pivot(role = "yaw", speed_deg_s = 180)`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TurretPivotDecl {
    /// The presentation rig role this tunes.
    pub role: String,
    /// Turn speed in degrees per second.
    pub speed_deg_s: f64,
    /// Lower arc limit in degrees. `None` turns freely below.
    pub min_deg: Option<f64>,
    /// Upper arc limit in degrees. `None` turns freely above.
    pub max_deg: Option<f64>,
}

/// A turret fire point's cadence (`muzzle(id = "main", rpm = 600)`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TurretMuzzleDecl {
    /// The presentation muzzle id this tunes.
    pub id: String,
    /// Rounds per minute.
    pub rpm: f64,
}

/// A 3D section (`section <id> { ... }`): gameplay only.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SectionDecl {
    /// Slash-namespaced section ID.
    pub id: SlashId,
    /// Player-facing name.
    pub name: String,
    /// Player-facing description.
    pub description: String,
    /// Hit points, authored as `integrity`. The field keeps its serde name
    /// `health` because the catalog digest a save pins hashes this form.
    pub health: f64,
    /// Mass density in tonnes per cubic build cell.
    pub density: f64,
    /// Physics collider.
    pub collider: ColliderShape,
    /// Structural mounting sockets.
    pub link_points: LinkPointsSpec,
    /// Optional override for salvage strip yield (`0..=1`).
    pub strip_yield: Option<f64>,
    /// Optional recipe input item guaranteed at least 1 unit on full-health strip.
    pub strip_keep: Option<SlashId>,
    /// Functional subsystem kind.
    pub kind: SectionKind,
    /// Source span.
    pub span: Span,
}

/// Target domain of a recipe output (`item` -> Inventory, `section` -> Hull).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RecipeOutputKind {
    /// Crafted into ship/station Inventory.
    Item,
    /// Assembled directly onto a ship Hull.
    Section,
}

/// One output line in a [`RecipeDecl`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecipeOutput {
    /// Item or Section namespace.
    pub kind: RecipeOutputKind,
    /// Produced item or section ID.
    pub id: SlashId,
    /// Produced quantity per batch.
    pub count: u64,
}

/// Standalone crafting or section-assembly recipe (inputs, outputs, optional duration).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RecipeDecl {
    /// Slash-namespaced recipe ID.
    pub id: SlashId,
    /// Input item IDs and required counts.
    pub inputs: Vec<(SlashId, u64)>,
    /// Output items or sections.
    pub outputs: Vec<RecipeOutput>,
    /// Crafting duration in seconds (`Some(> 0)` for item recipes, `None` for section assembly).
    pub duration_secs: Option<f64>,
    /// Source span.
    pub span: Span,
}

/// One parallel pack/item cost line inside a [`ResearchDecl`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ResearchCostLine {
    /// Base number of units consumed (`AMOUNT`).
    pub count: u64,
    /// Consumed item ID.
    pub item: SlashId,
    /// Play seconds per unit (`duration S`).
    pub duration_secs: f64,
}

/// Research tree node definition.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ResearchDecl {
    /// Slash-namespaced research node ID.
    pub id: SlashId,
    /// Player-facing name.
    pub name: String,
    /// Player-facing description.
    pub description: String,
    /// Prerequisite research node IDs.
    pub needs: Vec<SlashId>,
    /// Whether this node can be researched repeatedly.
    pub repeats: bool,
    /// Optional scaling formula over `level` (`0` = initial, `1` = first repeat, ...).
    pub repeat_scale: Option<Expr>,
    /// Parallel item/pack cost lines.
    pub cost: Vec<ResearchCostLine>,
    /// World effects applied upon completion.
    pub effects: Vec<CallExpr>,
    /// Source span.
    pub span: Span,
}

/// One item entry inside a single-list [`CargoBody`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CargoItemEntry {
    /// Item ID.
    pub item: SlashId,
    /// Quantity range or exact count.
    pub qty: IntRange,
    /// Optional draw weight (`None` = guaranteed entry; `Some(w)` = weighted roll).
    pub weight: Option<u32>,
}

/// Unified cargo specification (`items + credits`), used by both named `cargo` tables and inline `cargo { ... }`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CargoBody {
    /// Optional credit balance range or exact amount.
    pub credits: Option<IntRange>,
    /// Number of weighted draws from entries that have `weight: Some(_)`.
    pub rolls: u32,
    /// Single item list (entries without `weight` are always included).
    pub items: Vec<CargoItemEntry>,
}

/// Top-level named `cargo <id> { ... }` table.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CargoDecl {
    /// Slash-namespaced cargo table ID.
    pub id: SlashId,
    /// Cargo contents (`items + credits`).
    pub body: CargoBody,
    /// Source span.
    pub span: Span,
}

/// Either a reference to a named [`CargoDecl`] or an inline [`CargoBody`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CargoSpec {
    /// Named table reference (`cargo = base/courier_cargo`).
    Ref(SlashId),
    /// Inline block (`cargo { credits = 1800, items = [...] }`).
    Inline(CargoBody),
}

/// Asteroid gameplay definition (mining drops come from global `on OnAsteroidMined`).
/// The RON `AsteroidPresentation` of its id gives the texture and sound.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AsteroidDecl {
    /// Slash-namespaced asteroid ID.
    pub id: SlashId,
    /// Shading kind (`rock`, `metal`, `ice`, `carbon`).
    pub kind: String,
    /// Source span.
    pub span: Span,
}

/// Event handler shared by top-level global handlers and scenario scripts.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EventHandler {
    /// Event trigger name (`OnStart`, `OnItemUsed`, `OnAsteroidMined`, `OnDestroyed`, `OnDamage`, `OnDefeated`, ...).
    pub event: String,
    /// `Some` retires the handler the first time all filters pass, and names
    /// it in a save's spent set (`once <id>`): a global handler's id is
    /// `<mod>/<name>` in its own mod's namespace, a scenario handler's is a
    /// local name unique in its scenario. `None` runs every time.
    pub once: Option<SlashId>,
    /// What the handler is for, in the author's words (`label "wake"`).
    pub label: Option<String>,
    /// Where the editor's script canvas draws the handler, in canvas pixels
    /// (`at (120, 40)`). The runtime never reads it.
    pub at: Option<[f64; 2]>,
    /// Zero or more filter calls that must all pass.
    pub filters: Vec<CallExpr>,
    /// Ordered action/effect calls executed when filters pass.
    pub actions: Vec<CallExpr>,
    /// Source span.
    pub span: Span,
}

impl EventHandler {
    /// A new repair handler for an item, with an explicit debit and duration.
    pub fn repair_item_use(item: SlashId, health: f64, duration_secs: f64) -> Self {
        let named = |name: &str, value| CallArg {
            name: Some(name.into()),
            value,
        };
        let call = |name: &str, args| CallExpr {
            name: name.into(),
            args,
            span: Span::default(),
        };
        Self {
            event: "OnItemUsed".into(),
            once: None,
            label: None,
            at: None,
            filters: vec![call(
                "item",
                vec![named("id", CallArgValue::SlashId(item.clone()))],
            )],
            actions: vec![
                call(
                    "consume_item",
                    vec![
                        CallArg {
                            name: None,
                            value: CallArgValue::SlashId(item),
                        },
                        CallArg {
                            name: None,
                            value: CallArgValue::Int(1),
                        },
                    ],
                ),
                call(
                    "repair_section",
                    vec![
                        named("target", CallArgValue::Ident("most_damaged".into())),
                        named("health", CallArgValue::Float(health)),
                        named("duration", CallArgValue::DurationSecs(duration_secs)),
                    ],
                ),
            ],
            span: Span::default(),
        }
    }

    /// Rename the item of a repair handler, including its explicit debit if present.
    /// A handler that does not make an item usable is unchanged.
    pub fn rename_repair_item(&mut self, item: SlashId) {
        let Some((old, _)) = self.item_use_repair() else {
            return;
        };
        let old = old.clone();
        for call in self
            .filters
            .iter_mut()
            .filter(|call| call.name == "item")
            .chain(
                self.actions
                    .iter_mut()
                    .filter(|call| call.name == "consume_item"),
            )
        {
            for arg in &mut call.args {
                if matches!(&arg.value, CallArgValue::SlashId(id) if *id == old) {
                    arg.value = CallArgValue::SlashId(item.clone());
                }
            }
        }
    }

    /// The filtered item and repair call of a repair handler, before numeric or catalog checks.
    pub fn item_use_repair(&self) -> Option<(&SlashId, &CallExpr)> {
        if self.event != "OnItemUsed" {
            return None;
        }
        let item = self
            .filters
            .iter()
            .filter(|filter| filter.name == "item")
            .find_map(|filter| match filter.arg("id", 0)? {
                CallArgValue::SlashId(id) => Some(id),
                _ => None,
            })?;
        Some((
            item,
            self.actions
                .iter()
                .find(|action| action.name == "repair_section")?,
        ))
    }
}

/// PBR finish for a cladding surface (`top` or `wall`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurfaceFinish {
    /// Hex sRGB color (`"#7a663d"`).
    pub color: String,
    /// Roughness in `[0.0, 1.0]`.
    pub roughness: f64,
    /// Metallic in `[0.0, 1.0]`.
    pub metallic: f64,
}

/// One role block inside a [`FactionProfileDecl`] (`civilian`, `industrial`, `scavenger`, `armored`, `station`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FactionRoleProfile {
    /// Top cladding finish.
    pub top: SurfaceFinish,
    /// Wall cladding finish.
    pub wall: SurfaceFinish,
    /// Cladding style ID worn by hulls of this role.
    pub style: SlashId,
    /// Ship or station blueprint IDs the generator builds for this role.
    pub blueprints: Vec<SlashId>,
    /// Cargo table IDs the generator seeds hulls of this role with.
    pub cargo: Vec<SlashId>,
}

/// Open-world civilization generator profile (`faction_profile <id> { ... }`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FactionProfileDecl {
    /// Slash-namespaced profile ID.
    pub id: SlashId,
    /// Display name.
    pub name: String,
    /// Moddable faction name pool.
    pub name_variants: Vec<String>,
    /// Per-role generator config (`civilian`, `industrial`, `scavenger`, `armored`, `station`).
    pub roles: BTreeMap<String, FactionRoleProfile>,
    /// Source span.
    pub span: Span,
}

/// One section placed on a 3D hull lattice inside a [`HullBlueprintDecl`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlacedSection {
    /// Hull-local section instance ID (`"bridge"`, `"collar"`).
    pub id: String,
    /// Prototype [`SectionDecl`] ID.
    pub section: SlashId,
    /// 3D build-cell position `(x, y, z)`.
    pub pos: [f64; 3],
    /// 3D Euler rotation `(rx, ry, rz)` in degrees.
    pub rot: [f64; 3],
}

/// Pure 3D hull blueprint shared by both `ship` and `station`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HullBlueprintDecl {
    /// Slash-namespaced ship or station blueprint ID.
    pub id: SlashId,
    /// Picker display name.
    pub name: String,
    /// Whether the hull is an object and not a ship: no radar contact, marker
    /// or Map contact.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub prop: bool,
    /// 3D section placements.
    pub sections: Vec<PlacedSection>,
    /// Source span.
    pub span: Span,
}

/// Closed set of player-facing job kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum JobKind {
    /// Bring requested items to the posting station.
    Delivery,
    /// Recover cargo or wreck salvage.
    Salvage,
    /// Protect a ship along its route.
    Escort,
    /// Answer a stranded ship's distress call.
    Distress,
    /// Neutralize hostile targets.
    Bounty,
    /// Deliver supplies to a ship in space.
    Supply,
    /// Milestone: own N stations.
    OwnStation,
    /// Milestone: take out N non-player ships outside of any job requirement.
    RaidShips,
}

impl JobKind {
    /// Whether this kind reads a world milestone instead of generating an offer.
    pub const fn is_milestone(self) -> bool {
        matches!(self, Self::OwnStation | Self::RaidShips)
    }
}

/// Station board or milestone job definition (`job <id> { ... }`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct JobDecl {
    /// Slash-namespaced job ID.
    pub id: SlashId,
    /// Display name.
    pub name: String,
    /// Job category.
    pub kind: JobKind,
    /// Board draw weight (`0` = milestone-only, never posted on random station boards).
    pub weight: u32,
    /// Optional eligibility filter (`any`, `armed`, `has_section(cargo_intake)`).
    pub player_filter: Option<CallArgValue>,
    /// Candidate items for `delivery` / `supply` jobs.
    pub items: Vec<SlashId>,
    /// The item category a requested item must have (`category = raw`), or
    /// `None` for any category.
    pub category: Option<ItemCategoryType>,
    /// Requested item quantity range.
    pub qty: Option<IntRange>,
    /// Candidate target ship blueprints for `bounty` jobs.
    pub targets: Vec<SlashId>,
    /// Formula or constant expression for credit payout.
    pub reward_cr: Expr,
    /// Source span.
    pub span: Span,
}

/// One milestone step in a [`StartRoleDecl`]'s goal chain
/// (`ore = 3 x base/ore_delivery`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GoalStep {
    /// The step's id, unique in its goal: a save records a paid step by it.
    pub id: String,
    /// Number of completions required.
    pub count: u64,
    /// Referenced [`JobDecl`] ID.
    pub job: SlashId,
}

/// Goal chain on a [`StartRoleDecl`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RoleGoal {
    /// Goal display title.
    pub title: String,
    /// Ordered milestone steps.
    pub steps: Vec<GoalStep>,
}

/// New Game starter role definition (`start_role <id> { ... }`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StartRoleDecl {
    /// Slash-namespaced role ID.
    pub id: SlashId,
    /// Display name.
    pub name: String,
    /// Icon key (`drill`, `claw`, `container`, `star`, `shield`, `blades`).
    pub icon: String,
    /// Filled difficulty stars the New Game role list shows, `1..=3`.
    pub difficulty: u32,
    /// Gameplay summary.
    pub description: String,
    /// Background lore.
    pub lore: String,
    /// Starting ship blueprint ID.
    pub ship: SlashId,
    /// Starting hull cladding style ID.
    pub style: SlashId,
    /// Starting cargo (`items + credits`, named table or inline block).
    pub cargo: CargoSpec,
    /// Role milestone goal chain.
    pub goal: RoleGoal,
    /// Starting grant effects (`grant_research(...)`, `unlock_recipe(...)`, ...).
    pub grants: Vec<CallExpr>,
    /// Source span.
    pub span: Span,
}

/// Open-world encounter entry (`encounter <id> { ... }`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EncounterDecl {
    /// Slash-namespaced encounter ID.
    pub id: SlashId,
    /// Draw weight.
    pub weight: u32,
    /// Player eligibility filter (`any`, `armed`, ...).
    pub player_filter: CallArgValue,
    /// Encounter payload (`hail(...)`, `ambush(...)`, `derelict(...)`).
    pub kind: CallExpr,
    /// Source span.
    pub span: Span,
}

/// Scripted scenario definition (`scenario <id> { ... }`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScenarioDecl {
    /// Slash-namespaced scenario ID.
    pub id: SlashId,
    /// Display name.
    pub name: String,
    /// Description.
    pub description: String,
    /// Scenario role (`chapter`, `backdrop`, `lesson`).
    pub role: String,
    /// Skybox cubemap asset reference.
    pub cubemap: String,
    /// World configuration call (`void(interface = [...])` or `generated(...)`).
    pub world: CallExpr,
    /// Skybox brightness in lux; `None` takes the runtime default.
    pub skybox_brightness: Option<f64>,
    /// Menu thumbnail image asset reference; `None` shows no thumbnail.
    pub thumbnail: Option<String>,
    /// The only chips of the key row, by verb; `None` leaves the row to come
    /// and go as in free flight.
    pub keys: Option<Vec<String>>,
    /// A scenario playlist; omission keeps the dynamic music.
    pub music: Option<CallExpr>,
    /// Read-only queries sampled into scenario variables, each the record
    /// its runtime watch serializes to.
    pub watches: Vec<CallArgValue>,
    /// Scenario-scoped event handlers.
    pub handlers: Vec<EventHandler>,
    /// Source span.
    pub span: Span,
}
