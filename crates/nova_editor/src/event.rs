//! The document's SCRIPT: a handler is a node, and so is every filter, action
//! and beat inside it.
//!
//! The layout half of the document has been nodes since it existed - a ship is
//! a subtree, a rock is a node beside it. The script was not: it was a constant
//! in [`crate::scenario`], written out on save and stepped over on load, and
//! "the editor does not edit the script" was the honest way to say so. This
//! module is what changes that.
//!
//! THE TREE IS THE CONFIG. A [`ScenarioEventConfig`] is a handler with two
//! lists inside it, and a `Sequence` action has a list of steps each holding
//! another list of actions. Held as one component per handler, the panel would
//! be a wall of rows and a nested action would have no row at all. Held as
//! NODES - the filters and actions children of their handler, the steps
//! children of their sequence - each one is a thing to select, inspect and
//! delete, exactly like a rock. [`lower`] walks the tree back into the nested
//! lists; [`lift`] takes them apart again.
//!
//! WHAT A NODE HOLDS IS WHAT NOTHING ELSE HOLDS. An [`ActionNode`] for a
//! `Sequence` keeps the key and NOT the steps, because the steps are its
//! children; a [`FilterNode`] for `And` keeps no config at all, because both
//! operands are. A node that kept a copy of what its children hold would be a
//! second answer to the same question, and a save would have to pick one.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::{
    Allegiance, AssetRef, HandlerDesignId, ItemDesignId, RelationType, ResearchNodeDesignId,
};
use nova_scenario::prelude::*;
use nova_ship::prelude::WellTargetType;

use crate::{
    node::{id_order, split_ordinal, EditorNode, NextChildOrdinal, NodeId},
    scenario::DEFAULT_SKY,
};

/// One authored handler: the event it listens for, and the id it retires
/// under.
///
/// Its filters and actions are its children.
#[derive(Component, Debug, Clone, Reflect)]
pub(crate) struct EventNode {
    /// What this handler is FOR, in the author's own words.
    ///
    /// The trigger is not a name. Six handlers on `OnEnter` read as six copies
    /// of one row, and this is the line that tells them apart.
    pub(crate) label: Option<String>,
    /// The event this handler reacts to.
    pub(crate) trigger: EventConfig,
    /// The handler's `once` id: it retires the first time its filters pass,
    /// and a save names it spent by this id. A local name, unique in the
    /// scenario; lint refuses a duplicate. `None` runs every time.
    pub(crate) once: Option<String>,
    /// Where the handler stands on the script canvas. `None` lets the canvas
    /// lay it out. Out of the reflection walk: a position is dragged, never
    /// typed into a row.
    #[reflect(ignore)]
    pub(crate) position: Option<Vec2>,
}

impl Default for EventNode {
    fn default() -> Self {
        Self {
            label: None,
            trigger: EventConfig::OnStart,
            once: None,
            position: None,
        }
    }
}

/// One filter of a handler or of a gate.
#[derive(Component, Debug, Clone)]
pub(crate) struct FilterNode {
    /// Which filter it is, and that filter's own config.
    pub(crate) kind: FilterKind,
}

/// What a [`FilterNode`] is.
///
/// The two leaf arms carry their config; the three COMBINATOR arms carry
/// nothing, because what they combine are child filter nodes, and `Expression`
/// carries nothing because its comparison is a child too. That is the same
/// split `Sequence` gets one level up, and for the same reason: an operand
/// inside the node would be an operand the tree cannot show.
#[derive(Debug, Clone)]
pub(crate) enum FilterKind {
    /// Match the event's entities by id or type name.
    Entity(EntityFilterConfig),
    /// Compare scenario variables. Carries nothing: the comparison is its
    /// child expression node, the same way a combinator's operands are its
    /// child filters.
    Expression,
    /// Match a timer event by key.
    Timer(TimerFilterConfig),
    /// Match a scripted ship order's completion by key, ship or kind.
    ShipOrder(ShipOrderFilterConfig),
    /// Match a cinematic event by the scene's key.
    Cinematic(CinematicFilterConfig),
    /// Invert the one filter inside it.
    Not,
    /// Pass when both filters inside it pass.
    And,
    /// Pass when either filter inside it passes.
    Or,
}

/// One node of an expression: an operator whose operands are its children, or
/// a leaf that is typed.
///
/// THE OPERATOR IS THE NODE. Read as one line, `picket_warden_awake == false`
/// hides its own shape - the `==` is somewhere in the middle and the two things
/// it compares are found by reading outwards from it. As nodes the operator is
/// the row you land on and its operands hang under it, which is the shape the
/// comparison has.
///
/// A LEAF IS STILL TEXT. `4`, `"act_two"`, `beat`, `entity("courier").speed`
/// are one row each either way, and a tree that spent a node on every literal
/// would bury the operators this exists to show. The leaf holds a whole
/// expression, so anything the grammar can hold can still be typed into one
/// row - see [`crate::event::ExprChoice::Value`].
#[derive(Component, Debug, Clone)]
pub(crate) struct ExpressionNode {
    /// Which operator it is, or the value it holds.
    pub(crate) kind: ExprKind,
}

/// What an [`ExpressionNode`] is.
///
/// The comparisons are the root of a CONDITION and the rest are the root of a
/// VALUE, which is the same split the grammar has: a filter compares, and what
/// it compares are expressions.
#[derive(Debug, Clone)]
pub(crate) enum ExprKind {
    /// `left == right`.
    Equal,
    /// `left < right`.
    LessThan,
    /// `left > right`.
    GreaterThan,
    /// `left + right`.
    Add,
    /// `left - right`.
    Subtract,
    /// `left * right`.
    Multiply,
    /// `left / right`.
    Divide,
    /// A typed operand: a literal, a variable, a query, or any expression that
    /// fits one row.
    Value(ValueOperand),
    /// A query, picked rather than typed.
    Query(QueryOperand),
}

/// A leaf operand, as the one row it fits on.
///
/// The field is the authored expression itself, which reflects as an opaque
/// leaf and therefore edits as TEXT through `syntax.rs` - the same box, the
/// same parse and the same refusal a condition had before it was a tree.
#[derive(Debug, Clone, Reflect)]
pub(crate) struct ValueOperand {
    /// The operand.
    pub(crate) value: VariableExpressionNode,
}

/// A query operand, as the rows it is picked by.
///
/// Flat, so a switch of [`QueryReadType`] keeps the id and the item a builder
/// already picked. Only the fields the chosen read takes are shown (see
/// [`query_rows`](crate::inspect::query_rows)) and lowered.
#[derive(Debug, Clone, PartialEq, Reflect)]
pub(crate) struct QueryOperand {
    /// What the query reads.
    pub(crate) read: QueryReadType,
    /// The object the query reads from.
    #[reflect(@Names::Object)]
    pub(crate) id: String,
    /// The item the query counts.
    pub(crate) item: ItemDesignId,
}

/// Every query the grammar has, as one choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub(crate) enum QueryReadType {
    /// Seconds since this scenario started.
    Elapsed,
    /// The slug of the sector the player stands in. A generated world only.
    Sector,
    /// How the player looks out of the ship: `normal`, `free_look`, `combat`.
    View,
    /// Whether a message is on screen or still to come.
    Talking,
    /// How fast an object moves, in metres per second.
    Speed,
    /// How far a ship leans over, in degrees from level.
    Bank,
    /// How fast an object turns, in degrees per second.
    Spin,
    /// The structure a ship has left, in percent.
    Hull,
    /// How many torpedoes in flight are aimed at a ship.
    IncomingTorpedoes,
    Detection,
    /// The credits a ship holds.
    Credits,
    /// How many of one item a ship's hold carries.
    Items,
}

impl QueryReadType {
    /// Whether the read is of one object, and so takes an id.
    pub(crate) fn reads_an_object(self) -> bool {
        match self {
            QueryReadType::Elapsed
            | QueryReadType::Sector
            | QueryReadType::View
            | QueryReadType::Talking => false,
            QueryReadType::Speed
            | QueryReadType::Bank
            | QueryReadType::Spin
            | QueryReadType::Hull
            | QueryReadType::IncomingTorpedoes
            | QueryReadType::Detection
            | QueryReadType::Credits
            | QueryReadType::Items => true,
        }
    }
}

impl QueryOperand {
    /// The stock query: one that reads true in every scenario.
    fn stock() -> Self {
        Self {
            read: QueryReadType::Elapsed,
            id: String::new(),
            item: ItemDesignId::from(""),
        }
    }

    /// The operand that edits `query`.
    fn of(query: QueryConfig) -> Self {
        let stock = Self::stock();
        match query {
            QueryConfig::Scenario(ScenarioQuery { property }) => Self {
                read: match property {
                    ScenarioProperty::Elapsed => QueryReadType::Elapsed,
                    ScenarioProperty::Sector => QueryReadType::Sector,
                    ScenarioProperty::View => QueryReadType::View,
                    ScenarioProperty::Talking => QueryReadType::Talking,
                },
                ..stock
            },
            QueryConfig::Entity(EntityQuery { filter, property }) => {
                let (read, item) = match property {
                    EntityProperty::Speed => (QueryReadType::Speed, stock.item),
                    EntityProperty::Bank => (QueryReadType::Bank, stock.item),
                    EntityProperty::Spin => (QueryReadType::Spin, stock.item),
                    EntityProperty::Hull => (QueryReadType::Hull, stock.item),
                    EntityProperty::IncomingTorpedoes => {
                        (QueryReadType::IncomingTorpedoes, stock.item)
                    }
                    EntityProperty::Detection => (QueryReadType::Detection, stock.item),
                    EntityProperty::Credits => (QueryReadType::Credits, stock.item),
                    EntityProperty::Items(item) => (QueryReadType::Items, item),
                };
                Self {
                    read,
                    id: filter.id,
                    item,
                }
            }
        }
    }

    /// The query it authors.
    fn query(&self) -> QueryConfig {
        let scenario = |property| QueryConfig::Scenario(ScenarioQuery { property });
        let entity = |property| {
            QueryConfig::Entity(EntityQuery {
                filter: EntityQueryFilter {
                    id: self.id.clone(),
                },
                property,
            })
        };
        match self.read {
            QueryReadType::Elapsed => scenario(ScenarioProperty::Elapsed),
            QueryReadType::Sector => scenario(ScenarioProperty::Sector),
            QueryReadType::View => scenario(ScenarioProperty::View),
            QueryReadType::Talking => scenario(ScenarioProperty::Talking),
            QueryReadType::Speed => entity(EntityProperty::Speed),
            QueryReadType::Bank => entity(EntityProperty::Bank),
            QueryReadType::Spin => entity(EntityProperty::Spin),
            QueryReadType::Hull => entity(EntityProperty::Hull),
            QueryReadType::IncomingTorpedoes => entity(EntityProperty::IncomingTorpedoes),
            QueryReadType::Detection => entity(EntityProperty::Detection),
            QueryReadType::Credits => entity(EntityProperty::Credits),
            QueryReadType::Items => entity(EntityProperty::Items(self.item.clone())),
        }
    }
}

/// One action of a handler or of a sequence step.
#[derive(Component, Debug, Clone)]
pub(crate) struct ActionNode {
    /// Which action it is, and that action's own config.
    pub(crate) kind: ActionKind,
}

/// What an [`ActionNode`] is: an action the config holds whole, or the head of
/// one whose innards are its children.
///
/// The headed arms are the actions that CONTAIN something the tree can show - a
/// chain of beats, an expression, a list of choices - and each keeps the fields left
/// over once that something is a child. See the module note.
#[derive(Debug, Clone)]
#[expect(
    clippy::large_enum_variant,
    reason = "the leaf IS the whole action config. Boxing it buys a few hundred bytes on a tree of at most a few hundred nodes, and costs every nested pattern over it a manual deref."
)]
pub(crate) enum ActionKind {
    /// An action the config holds whole.
    Leaf(EventActionConfig),
    /// A `Sequence`: the key lives here, the steps are children.
    Sequence(SequenceHead),
    /// A `Cinematic`: the key and the skip flag live here, the beats are
    /// children. The same node shape as a sequence, because a scene IS one -
    /// what the wrapper adds is the ending, and the ending is a handler.
    Cinematic(CinematicHead),
    /// A `VariableSet`: the key lives here, the value is a child expression.
    VariableSet(VariableSetHead),
    /// A `PickOne`: the choices are child actions, and it has no other field.
    PickOne,
}

/// A sequence's own fields, minus the steps.
#[derive(Component, Debug, Clone, Default, Reflect)]
pub(crate) struct SequenceHead {
    /// Scenario-local key the engine files the cursor under.
    pub(crate) key: String,
}

/// A cinematic's own fields, minus the beats.
#[derive(Component, Debug, Clone, Default, Reflect)]
pub(crate) struct CinematicHead {
    /// Scenario-local key the engine files the cursor under, and the key both
    /// cinematic events report.
    #[reflect(@Names::Cinematic)]
    pub(crate) key: String,
    /// Whether the player may leave the scene early.
    pub(crate) skippable: bool,
}

/// A variable set's own field, minus the expression.
#[derive(Component, Debug, Clone, Default, Reflect)]
pub(crate) struct VariableSetHead {
    /// The scenario variable this action writes.
    #[reflect(@Names::Variable)]
    pub(crate) key: String,
}

/// One step of a sequence: what it waits for by the clock, and how long it may
/// wait. Its gate and its actions are children.
#[derive(Component, Debug, Clone, Default, Reflect)]
pub(crate) struct StepNode {
    /// Seconds on the scenario clock from when the step became current.
    pub(crate) after: Option<f64>,
    /// How long the step may wait before the run is declared stuck.
    pub(crate) deadline: Option<f64>,
}

/// A step's `until` gate: the event it waits for. Its filters are children.
///
/// A node rather than a field of [`StepNode`] because a gate HAS filters, and
/// a step with no gate is a step with no gate node - which is the whole of
/// `until: Option<..>` with nothing left over.
#[derive(Component, Debug, Clone, Reflect)]
pub(crate) struct GateNode {
    /// The event kind the step waits for.
    pub(crate) trigger: EventConfig,
}

impl Default for GateNode {
    fn default() -> Self {
        Self {
            trigger: EventConfig::OnEnter,
        }
    }
}

/// What a handler reads as: its trigger, then the name its author gave it.
///
/// BOTH, because they answer different questions. `On Enter` says WHEN the
/// handler runs and `picket warden wakes` says WHAT it is for, and a row
/// showing one of them leaves the other unanswerable from the tree.
pub(crate) fn handler_text(event: &EventNode) -> String {
    let trigger = event_label(event.trigger);
    match event
        .label
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty())
    {
        Some(label) => format!("{trigger} - {label}"),
        None => trigger.to_string(),
    }
}

/// What a handler's trigger is called in the panel.
///
/// The RON name with spaces in it, not a rewording: the string a builder types
/// into a hand-written mod is the string the row shows, so the panel teaches
/// the format rather than a second vocabulary for it.
pub(crate) fn event_label(name: EventConfig) -> &'static str {
    name.label()
}

/// The filter kinds the editor can add, in the order a menu lists them.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub(crate) enum FilterChoice {
    /// Match by entity id or type name.
    Entity,
    /// Compare scenario variables.
    Expression,
    /// Match a timer by key.
    Timer,
    /// Match a scripted ship order's completion.
    ShipOrder,
    /// Match a cinematic by key.
    Cinematic,
    /// Invert one filter.
    Not,
    /// Both.
    And,
    /// Either.
    Or,
}

impl FilterChoice {
    /// Every filter a handler can be given.
    pub(crate) const ALL: [FilterChoice; 8] = [
        FilterChoice::Entity,
        FilterChoice::Expression,
        FilterChoice::Timer,
        FilterChoice::ShipOrder,
        FilterChoice::Cinematic,
        FilterChoice::Not,
        FilterChoice::And,
        FilterChoice::Or,
    ];

    /// The row label.
    pub(crate) fn label(self) -> &'static str {
        match self {
            FilterChoice::Entity => "Entity",
            FilterChoice::Expression => "Expression",
            FilterChoice::Timer => "Timer",
            FilterChoice::ShipOrder => "Ship Order",
            FilterChoice::Cinematic => "Cinematic",
            FilterChoice::Not => "Not",
            FilterChoice::And => "And",
            FilterChoice::Or => "Or",
        }
    }

    /// The stem a minted id is named after.
    pub(crate) fn stem(self) -> &'static str {
        match self {
            FilterChoice::Entity => "entity",
            FilterChoice::Expression => "expression",
            FilterChoice::Timer => "timer",
            FilterChoice::ShipOrder => "order",
            FilterChoice::Cinematic => "scene",
            FilterChoice::Not => "not",
            FilterChoice::And => "and",
            FilterChoice::Or => "or",
        }
    }

    /// How many child filters this kind takes. Zero for a leaf.
    pub(crate) fn operands(self) -> usize {
        match self {
            FilterChoice::Entity
            | FilterChoice::Expression
            | FilterChoice::Timer
            | FilterChoice::ShipOrder
            | FilterChoice::Cinematic => 0,
            FilterChoice::Not => 1,
            FilterChoice::And | FilterChoice::Or => 2,
        }
    }

    /// A fresh filter of this kind. Every field is EMPTY rather than guessed:
    /// a filter that arrived matching something would gate a handler on a
    /// choice nobody made.
    pub(crate) fn stock(self) -> FilterKind {
        match self {
            FilterChoice::Entity => FilterKind::Entity(EntityFilterConfig::default()),
            FilterChoice::Expression => FilterKind::Expression,
            FilterChoice::Timer => FilterKind::Timer(TimerFilterConfig { key: String::new() }),
            FilterChoice::ShipOrder => FilterKind::ShipOrder(ShipOrderFilterConfig::default()),
            FilterChoice::Cinematic => {
                FilterKind::Cinematic(CinematicFilterConfig { key: String::new() })
            }
            FilterChoice::Not => FilterKind::Not,
            FilterChoice::And => FilterKind::And,
            FilterChoice::Or => FilterKind::Or,
        }
    }
}

/// The operator kinds an expression node can be switched to, in the order the
/// panel lists them: the comparisons first, because a condition's root is one
/// of those and that is the row a builder lands on.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub(crate) enum ExprChoice {
    /// Equality.
    Equal,
    /// Less than.
    LessThan,
    /// Greater than.
    GreaterThan,
    /// Sum.
    Add,
    /// Difference.
    Subtract,
    /// Product.
    Multiply,
    /// Quotient.
    Divide,
    /// A typed operand.
    Value,
    /// A live reading of the running scenario, of a ship or of the world.
    Query,
}

impl ExprChoice {
    /// Every operator, and the leaf.
    pub(crate) const ALL: [ExprChoice; 9] = [
        ExprChoice::Equal,
        ExprChoice::LessThan,
        ExprChoice::GreaterThan,
        ExprChoice::Add,
        ExprChoice::Subtract,
        ExprChoice::Multiply,
        ExprChoice::Divide,
        ExprChoice::Value,
        ExprChoice::Query,
    ];

    /// The row label: the SYMBOL, not the word for it.
    ///
    /// `==` is what the grammar spells and what the file holds, and a column of
    /// symbols is a column the eye can pick an operator out of - which is the
    /// whole reason these are nodes.
    pub(crate) fn label(self) -> &'static str {
        match self {
            ExprChoice::Equal => "==",
            ExprChoice::LessThan => "<",
            ExprChoice::GreaterThan => ">",
            ExprChoice::Add => "+",
            ExprChoice::Subtract => "-",
            ExprChoice::Multiply => "*",
            ExprChoice::Divide => "/",
            ExprChoice::Value => "value",
            ExprChoice::Query => "query",
        }
    }

    /// The stem a minted id is named after. Words, not symbols: an id is typed
    /// into a filter field and read in a file.
    pub(crate) fn stem(self) -> &'static str {
        match self {
            ExprChoice::Equal => "equal",
            ExprChoice::LessThan => "less",
            ExprChoice::GreaterThan => "greater",
            ExprChoice::Add => "add",
            ExprChoice::Subtract => "subtract",
            ExprChoice::Multiply => "multiply",
            ExprChoice::Divide => "divide",
            ExprChoice::Value => "value",
            ExprChoice::Query => "query",
        }
    }

    /// How many operands the kind takes. Every operator is binary; a value
    /// and a query take none.
    pub(crate) fn operands(self) -> usize {
        match self {
            ExprChoice::Value | ExprChoice::Query => 0,
            _ => 2,
        }
    }

    /// Whether this kind compares - and so may only ever be a condition's root.
    pub(crate) fn compares(self) -> bool {
        matches!(
            self,
            ExprChoice::Equal | ExprChoice::LessThan | ExprChoice::GreaterThan
        )
    }

    /// A fresh node of this kind. A value arrives as `0`, which is a whole
    /// expression that evaluates - an empty box would be a condition that
    /// cannot be read until it is finished.
    pub(crate) fn stock(self) -> ExprKind {
        match self {
            ExprChoice::Equal => ExprKind::Equal,
            ExprChoice::LessThan => ExprKind::LessThan,
            ExprChoice::GreaterThan => ExprKind::GreaterThan,
            ExprChoice::Add => ExprKind::Add,
            ExprChoice::Subtract => ExprKind::Subtract,
            ExprChoice::Multiply => ExprKind::Multiply,
            ExprChoice::Divide => ExprKind::Divide,
            ExprChoice::Value => ExprKind::Value(ValueOperand { value: number(0.0) }),
            ExprChoice::Query => ExprKind::Query(QueryOperand::stock()),
        }
    }
}

/// Which operator a node holds, as a choice.
pub(crate) fn expr_choice(kind: &ExprKind) -> ExprChoice {
    match kind {
        ExprKind::Equal => ExprChoice::Equal,
        ExprKind::LessThan => ExprChoice::LessThan,
        ExprKind::GreaterThan => ExprChoice::GreaterThan,
        ExprKind::Add => ExprChoice::Add,
        ExprKind::Subtract => ExprChoice::Subtract,
        ExprKind::Multiply => ExprChoice::Multiply,
        ExprKind::Divide => ExprChoice::Divide,
        ExprKind::Value(_) => ExprChoice::Value,
        ExprKind::Query(_) => ExprChoice::Query,
    }
}

/// The same config, for writing.
pub(crate) fn expr_config_mut(kind: &mut ExprKind) -> Option<&mut dyn PartialReflect> {
    match kind {
        ExprKind::Value(operand) => Some(operand),
        ExprKind::Query(operand) => Some(operand),
        _ => None,
    }
}

/// An expression that is one number.
fn number(value: f64) -> VariableExpressionNode {
    VariableExpressionNode::new_term(VariableTermNode::new_factor(
        VariableFactorNode::new_literal(VariableLiteral::Number(value)),
    ))
}

/// Which filter a node holds, as a choice.
pub(crate) fn filter_choice(kind: &FilterKind) -> FilterChoice {
    match kind {
        FilterKind::Entity(_) => FilterChoice::Entity,
        FilterKind::Expression => FilterChoice::Expression,
        FilterKind::Timer(_) => FilterChoice::Timer,
        FilterKind::ShipOrder(_) => FilterChoice::ShipOrder,
        FilterKind::Cinematic(_) => FilterChoice::Cinematic,
        FilterKind::Not => FilterChoice::Not,
        FilterKind::And => FilterChoice::And,
        FilterKind::Or => FilterChoice::Or,
    }
}

/// The config a filter node carries, for reading. `None` for a filter whose
/// content is its children: a combinator, or the comparison.
pub(crate) fn filter_config(kind: &FilterKind) -> Option<&dyn PartialReflect> {
    match kind {
        FilterKind::Entity(config) => Some(config),
        FilterKind::Timer(config) => Some(config),
        FilterKind::ShipOrder(config) => Some(config),
        FilterKind::Cinematic(config) => Some(config),
        FilterKind::Expression | FilterKind::Not | FilterKind::And | FilterKind::Or => None,
    }
}

/// The same config, for writing.
pub(crate) fn filter_config_mut(kind: &mut FilterKind) -> Option<&mut dyn PartialReflect> {
    match kind {
        FilterKind::Entity(config) => Some(config),
        FilterKind::Timer(config) => Some(config),
        FilterKind::ShipOrder(config) => Some(config),
        FilterKind::Cinematic(config) => Some(config),
        FilterKind::Expression | FilterKind::Not | FilterKind::And | FilterKind::Or => None,
    }
}

/// The config an action node carries, for reading.
///
/// A `Sequence` hands back its HEAD - the key - and not its steps, which are
/// child nodes with panels of their own.
pub(crate) fn action_config(kind: &ActionKind) -> Option<&dyn PartialReflect> {
    match kind {
        ActionKind::Sequence(head) => Some(head),
        ActionKind::Cinematic(head) => Some(head),
        ActionKind::VariableSet(head) => Some(head),
        ActionKind::PickOne => None,
        ActionKind::Leaf(action) => action.payload(),
    }
}

/// The same config, for writing.
pub(crate) fn action_config_mut(kind: &mut ActionKind) -> Option<&mut dyn PartialReflect> {
    match kind {
        ActionKind::Sequence(head) => Some(head),
        ActionKind::Cinematic(head) => Some(head),
        ActionKind::VariableSet(head) => Some(head),
        ActionKind::PickOne => None,
        ActionKind::Leaf(action) => action.payload_mut(),
    }
}

/// The action kinds the editor can add, in the order the table declares them:
/// the mission surface first (what a player is told to do), then the world,
/// then the ships in it, then the run's own flow, and the authoring aids last.
///
/// The list, the labels and the id stems are the scenario crate's own table
/// ([`ActionTag`]), not a copy: an action the menu skipped would be one a
/// hand-written mod can hold and the editor would silently drop on the next
/// save, and a second list is exactly how that happens.
pub(crate) type ActionChoice = ActionTag;

/// What the editor adds to the scenario crate's action table: the value a
/// freshly added action starts life as.
///
/// An inherent method is not available on a type this crate does not own, and
/// the default belongs here rather than in the engine: it is authoring policy,
/// not vocabulary.
pub(crate) trait ActionChoiceExt {
    /// A fresh action of this kind. A spawn or scatter starts from the stock
    /// rock `rocks` names, or from a beacon when there is none.
    fn stock(self, rocks: Option<&RockDesigns>) -> ActionKind;
}

impl ActionChoiceExt for ActionChoice {
    /// A fresh action of this kind.
    ///
    /// Every id field is EMPTY. A stock action that arrived naming
    /// `player_spaceship` would look authored, and a builder who never opened
    /// its panel would ship a handler pointed at a ship they never chose.
    fn stock(self, rocks: Option<&RockDesigns>) -> ActionKind {
        let action = match self {
            ActionChoice::Objective => {
                EventActionConfig::Objective(ObjectiveActionConfig::new("", "A new objective"))
            }
            ActionChoice::ObjectiveComplete => {
                EventActionConfig::ObjectiveComplete(ObjectiveCompleteActionConfig {
                    id: String::new(),
                })
            }
            ActionChoice::ObjectiveMarkerAttach => {
                EventActionConfig::ObjectiveMarkerAttach(ObjectiveMarkerAttachActionConfig {
                    target_id: String::new(),
                    label: String::new(),
                    next: false,
                })
            }
            ActionChoice::ObjectiveMarkerDetach => {
                EventActionConfig::ObjectiveMarkerDetach(ObjectiveMarkerDetachActionConfig {
                    target_id: String::new(),
                })
            }
            ActionChoice::NarrativeCue => {
                EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                    objective: None,
                    // Blanks the author fills in.
                    speaker: String::new(),
                    text: String::new(),
                    hint: None,
                    dwell: None,
                    icon: None,
                })
            }
            ActionChoice::HudReadout => EventActionConfig::HudReadout(HudReadoutActionConfig {
                slot: String::new(),
                variable: String::new(),
                format: HudReadoutFormatConfig::default(),
                label: None,
                visible: true,
            }),
            ActionChoice::SetRibbonKeys => {
                EventActionConfig::SetRibbonKeys(SetRibbonKeysActionConfig { keys: Vec::new() })
            }
            ActionChoice::HintEmphasisSet => {
                EventActionConfig::HintEmphasisSet(HintEmphasisSetActionConfig {
                    verb: String::new(),
                })
            }
            ActionChoice::HintEmphasisClear => {
                EventActionConfig::HintEmphasisClear(HintEmphasisClearActionConfig {
                    verb: String::new(),
                })
            }
            ActionChoice::SpawnScenarioObject => {
                EventActionConfig::SpawnScenarioObject(stock_object(rocks))
            }
            ActionChoice::SpawnStartRole => EventActionConfig::SpawnStartRole(StartRoleSpawnConfig),
            ActionChoice::ScatterObjects => {
                EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                    id_prefix: String::new(),
                    count: 8,
                    seed: 1,
                    region: ScatterRegion::Box {
                        min: Meters3(Vec3::splat(-1000.0)),
                        max: Meters3(Vec3::splat(1000.0)),
                    },
                    template: stock_object(rocks),
                    asteroid_radius: None,
                    asteroid_designs: rocks
                        .map(crate::node::stock_rock)
                        .map(|rock| vec![(rock.design, rock.kind, 1)])
                        .unwrap_or_default(),
                    min_separation: None,
                })
            }
            ActionChoice::SpawnCanister => {
                EventActionConfig::SpawnCanister(SpawnCanisterActionConfig {
                    item: ItemDesignId::from(""),
                    count: 1,
                    position: Meters3::ZERO,
                })
            }
            ActionChoice::DestroyShip => {
                EventActionConfig::DestroyShip(DestroyShipActionConfig { id: String::new() })
            }
            ActionChoice::DespawnScenarioObject => {
                EventActionConfig::DespawnScenarioObject(DespawnScenarioObjectActionConfig {
                    id: String::new(),
                })
            }
            ActionChoice::CreateScenarioArea => {
                EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                    id: String::new(),
                    name: String::new(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                    radius: Meters(1000.0),
                })
            }
            ActionChoice::SetSkybox => EventActionConfig::SetSkybox(SetSkyboxActionConfig {
                cubemap: AssetRef::from(DEFAULT_SKY),
                brightness: None,
            }),
            ActionChoice::SetCamera => EventActionConfig::SetCamera(SetCameraActionConfig {
                blend: None,
                position: Meters3::new(0.0, 400.0, 1200.0),
                look_at: Meters3::ZERO,
            }),
            ActionChoice::SetCameraAnchor => {
                EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
                    blend: None,
                    anchor: String::new(),
                    offset: Meters3::new(0.0, 40.0, 120.0),
                    frame: CameraOffsetFrame::Local,
                    look_at: CameraLookAtConfig::Anchor,
                })
            }
            ActionChoice::ReleaseCamera => {
                EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig)
            }
            ActionChoice::SuspendPlayerControl => {
                EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig)
            }
            ActionChoice::ResumePlayerControl => {
                EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig)
            }
            ActionChoice::Screenshot => EventActionConfig::Screenshot(ScreenshotActionConfig {
                path: "shot.png".to_string(),
            }),
            ActionChoice::SetShipCapabilityStop => {
                EventActionConfig::SetShipCapabilityStop(SetShipCapabilityStopActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::SetShipCapabilityGoto => {
                EventActionConfig::SetShipCapabilityGoto(SetShipCapabilityGotoActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::SetShipCapabilityOrbit => {
                EventActionConfig::SetShipCapabilityOrbit(SetShipCapabilityOrbitActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::SetShipCapabilityLock => {
                EventActionConfig::SetShipCapabilityLock(SetShipCapabilityLockActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::SetShipCapabilityRcs => {
                EventActionConfig::SetShipCapabilityRcs(SetShipCapabilityRcsActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::SetShipCapabilityPointDefense => {
                EventActionConfig::SetShipCapabilityPointDefense(
                    SetShipCapabilityPointDefenseActionConfig {
                        id: String::new(),
                        enabled: true,
                    },
                )
            }
            ActionChoice::SetAllegiance => {
                EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
                    id: String::new(),
                    allegiance: Allegiance::Enemy,
                })
            }
            ActionChoice::MoveShipTo => EventActionConfig::MoveShipTo(MoveShipToActionConfig {
                order: String::new(),
                ship: String::new(),
                position: Meters3::ZERO,
                arrival_standoff: None,
            }),
            ActionChoice::ForceAlign => EventActionConfig::ForceAlign(ForceAlignActionConfig {
                order: String::new(),
                ship: String::new(),
                look_at: Meters3::ZERO,
                tolerance_degrees: 2.0,
            }),
            ActionChoice::StopShip => EventActionConfig::StopShip(StopShipActionConfig {
                order: String::new(),
                ship: String::new(),
            }),
            ActionChoice::ZeroShipMotion => {
                EventActionConfig::ZeroShipMotion(ZeroShipMotionActionConfig { id: String::new() })
            }
            ActionChoice::PatrolShip => EventActionConfig::PatrolShip(PatrolShipActionConfig {
                order: String::new(),
                ship: String::new(),
                waypoints: Vec::new(),
            }),
            ActionChoice::OrbitShip => EventActionConfig::OrbitShip(OrbitShipActionConfig {
                order: String::new(),
                ship: String::new(),
                well: WellTargetType::Authored(String::new()),
            }),
            ActionChoice::ClearShipOrder => {
                EventActionConfig::ClearShipOrder(ClearShipOrderActionConfig {
                    ship: String::new(),
                })
            }
            ActionChoice::GrantCredits => {
                EventActionConfig::GrantCredits(GrantCreditsActionConfig {
                    ship: String::new(),
                    amount: 100,
                })
            }
            ActionChoice::GiveItems => EventActionConfig::GiveItems(GiveItemsActionConfig {
                ship: String::new(),
                item: ItemDesignId::from(""),
                count: 1,
            }),
            ActionChoice::TakeItems => EventActionConfig::TakeItems(TakeItemsActionConfig {
                ship: String::new(),
                item: ItemDesignId::from(""),
                count: 1,
            }),
            ActionChoice::PostJob => EventActionConfig::PostJob(PostJobActionConfig {
                station: String::new(),
                key: "job".to_string(),
                item: ItemDesignId::from(""),
                count: 1,
                reward_cr: 100,
            }),
            ActionChoice::SetRelation => EventActionConfig::SetRelation(SetRelationActionConfig {
                body: String::new(),
                relation: RelationType::Neutral,
            }),
            ActionChoice::SetStationPriceMultiplier => {
                EventActionConfig::SetStationPriceMultiplier(
                    SetStationPriceMultiplierActionConfig {
                        station: String::new(),
                        multiplier: 1.0,
                    },
                )
            }
            ActionChoice::GrantResearch => {
                EventActionConfig::GrantResearch(GrantResearchActionConfig {
                    node: ResearchNodeDesignId::from(""),
                })
            }
            ActionChoice::SetAILeash => EventActionConfig::SetAILeash(SetAILeashActionConfig {
                ship: String::new(),
                leash: None,
            }),
            ActionChoice::SetAIEngageRange => {
                EventActionConfig::SetAIEngageRange(SetAIEngageRangeActionConfig {
                    ship: String::new(),
                    range: None,
                })
            }
            ActionChoice::SetAIPointDefenseRange => {
                EventActionConfig::SetAIPointDefenseRange(SetAIPointDefenseRangeActionConfig {
                    ship: String::new(),
                    range: None,
                })
            }
            ActionChoice::ForceRailgunFire => {
                EventActionConfig::ForceRailgunFire(ForceRailgunFireActionConfig {
                    ship: String::new(),
                    section: String::new(),
                })
            }
            ActionChoice::ForceTorpedoFire => {
                EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
                    ship: String::new(),
                    section: String::new(),
                    target: String::new(),
                })
            }
            ActionChoice::SetInfiniteAmmo => {
                EventActionConfig::SetInfiniteAmmo(SetInfiniteAmmoActionConfig {
                    id: String::new(),
                    enabled: true,
                })
            }
            ActionChoice::RefillAmmo => EventActionConfig::RefillAmmo(RefillAmmoActionConfig {
                id: String::new(),
                section: None,
            }),
            ActionChoice::Outcome => EventActionConfig::Outcome(OutcomeActionConfig::new(
                ScenarioOutcomeKind::Victory,
                "",
            )),
            ActionChoice::NextScenario => {
                EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: String::new(),
                    linger: true,
                    delay: None,
                })
            }
            ActionChoice::BackdropDone => EventActionConfig::BackdropDone(BackdropDoneActionConfig),
            // The two arms whose steps are children, so the node holds the
            // head and the caller adds a first step beside it.
            ActionChoice::Sequence => return ActionKind::Sequence(SequenceHead::default()),
            ActionChoice::Cinematic => return ActionKind::Cinematic(CinematicHead::default()),
            ActionChoice::PickOne => return ActionKind::PickOne,
            ActionChoice::CinematicTitle => {
                EventActionConfig::CinematicTitle(CinematicTitleActionConfig {
                    corner: ScreenCornerConfig::default(),
                    location: String::new(),
                    date: String::new(),
                    note: String::new(),
                    seconds: 8.0,
                })
            }
            ActionChoice::ScreenEffect => {
                EventActionConfig::ScreenEffect(ScreenEffectActionConfig {
                    effect: ScreenEffectType::Alert,
                    color: Color::srgb(1.0, 0.1, 0.08),
                    intensity: 0.8,
                    seconds: 4.0,
                    pulses: 4,
                    sound: None,
                })
            }
            ActionChoice::ShipScan => EventActionConfig::ShipScan(ShipScanActionConfig {
                ship: String::new(),
                seconds: 12.0,
                pulses: 3,
                target: None,
                color: Color::srgb(0.2, 0.9, 1.0),
            }),
            ActionChoice::EndTalk => EventActionConfig::EndTalk(EndTalkActionConfig),
            ActionChoice::ClearScreenEffect => {
                EventActionConfig::ClearScreenEffect(ClearScreenEffectActionConfig)
            }
            ActionChoice::CancelCinematic => {
                EventActionConfig::CancelCinematic(CancelCinematicActionConfig {
                    key: String::new(),
                })
            }
            ActionChoice::PlaySound => EventActionConfig::PlaySound(PlaySoundActionConfig {
                sound: AssetRef::default(),
                category: nova_sound::prelude::SoundCategoryType::Cockpit,
                at: SoundAtConfig::Ui,
            }),
            // A fresh block carries the fades the director uses for a
            // situation change, so a beat that only names its song sounds
            // like the rest of the game.
            ActionChoice::PlayMusic => EventActionConfig::PlayMusic(PlayMusicActionConfig {
                sound: AssetRef::default(),
                fade_in: MusicContextType::Cruise.fade_in_secs(),
                then: MusicThenType::Resume,
                in_combat: MusicInCombatType::Yield,
            }),
            ActionChoice::StopMusic => EventActionConfig::StopMusic(StopMusicActionConfig {
                fade_out: MusicContextType::Scenario.fade_out_secs(),
            }),
            ActionChoice::TimerStart => EventActionConfig::TimerStart(TimerStartActionConfig {
                key: String::new(),
                seconds: number(10.0),
            }),
            ActionChoice::TimerCancel => {
                EventActionConfig::TimerCancel(TimerCancelActionConfig { key: String::new() })
            }
            // The second arm whose innards are children: the value is an
            // expression node beside the key, not a field inside it.
            ActionChoice::VariableSet => return ActionKind::VariableSet(VariableSetHead::default()),
            ActionChoice::DebugMessage => {
                EventActionConfig::DebugMessage(DebugMessageActionConfig {
                    message: String::new(),
                })
            }
        };
        ActionKind::Leaf(action)
    }
}

/// The object a fresh spawn or scatter starts from: a small unnamed rock, so
/// the action reads as placed rather than as configured. A beacon when there
/// is no stock rock: the base manifest names the rock's design.
fn stock_object(rocks: Option<&RockDesigns>) -> ScenarioObjectConfig {
    let choice = if rocks.is_some() {
        crate::node::ObjectChoice::Asteroid
    } else {
        crate::node::ObjectChoice::Beacon
    };
    let stock = choice
        .stock(rocks)
        .expect("a rock with designs and a beacon always stock");
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: String::new(),
            name: String::new(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: stock.kind,
    }
}

/// Which action a node holds, as a choice.
pub(crate) fn action_choice(kind: &ActionKind) -> ActionChoice {
    match kind {
        ActionKind::Sequence(_) => ActionChoice::Sequence,
        ActionKind::Cinematic(_) => ActionChoice::Cinematic,
        ActionKind::VariableSet(_) => ActionChoice::VariableSet,
        ActionKind::PickOne => ActionChoice::PickOne,
        ActionKind::Leaf(action) => action.tag(),
    }
}

/// The node the script hangs from: one per document, under the scenario.
///
/// Its own node rather than hanging handlers straight off the scenario so the
/// script has its own ID SPACE. `event_1` and `asteroid_1` are minted from
/// different counters and can never be the same node, which is what lets the
/// EVENTS tab number its rows from one while the world keeps its own.
#[derive(Component, Debug, Clone)]
pub(crate) struct ScriptNode;

/// A container whose children are drawn under it in the tree.
///
/// Absence is COLLAPSED, which is what makes a loaded script readable: a
/// shipped scenario is a hundred nodes deep and a rail that opened all of them
/// is a wall of rows with the handler you added at the bottom of it. The mark
/// is a view of the document and not part of it - nothing saves or lowers it.
#[derive(Component, Debug)]
pub(crate) struct Expanded;

/// Take a handler list apart into nodes under a fresh script node.
///
/// The inverse of [`ScriptNodes::lower`], and the only thing that creates the
/// script node. Ids are minted in AUTHORED ORDER, because the ordinal is what
/// the lowering sorts by: an action list read back in a different order is a
/// different scenario.
pub(crate) fn lift(
    commands: &mut Commands,
    scenario: Entity,
    events: Vec<ScenarioEventConfig>,
) -> Entity {
    let script = commands
        .spawn((
            EditorNode,
            ScriptNode,
            NodeId("script".to_string()),
            NextChildOrdinal(u32::try_from(events.len()).unwrap_or(u32::MAX)),
            Name::new("Script Node"),
            ChildOf(scenario),
        ))
        .id();
    for (index, event) in events.into_iter().enumerate() {
        lift_event(commands, script, ordinal_at(index), event);
    }
    script
}

/// The 1-based ordinal of the `index`th child.
fn ordinal_at(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// How many children a node will have, as an ordinal counter.
fn counter(count: usize) -> NextChildOrdinal {
    NextChildOrdinal(u32::try_from(count).unwrap_or(u32::MAX))
}

fn lift_event(
    commands: &mut Commands,
    script: Entity,
    ordinal: u32,
    event: ScenarioEventConfig,
) -> Entity {
    let node = commands
        .spawn((
            EditorNode,
            EventNode {
                label: event.label,
                trigger: event.name,
                once: event.once.map(|id| id.as_str().to_owned()),
                position: event.position,
            },
            NodeId(format!("event_{ordinal}")),
            counter(event.filters.len() + event.actions.len()),
            Name::new(format!("Event Node event_{ordinal}")),
            ChildOf(script),
        ))
        .id();
    // FILTERS FIRST, then actions, through one ordinal space. Each list keeps
    // its own order because the lowering reads the two apart by component and
    // sorts each by ordinal.
    let mut next = 0;
    for filter in event.filters {
        next += 1;
        lift_filter(commands, node, next, filter);
    }
    for action in event.actions {
        next += 1;
        lift_action(commands, node, next, action);
    }
    node
}

fn lift_filter(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    filter: EventFilterConfig,
) -> Entity {
    let (kind, operands, condition) = match filter {
        EventFilterConfig::Entity(config) => (FilterKind::Entity(config), Vec::new(), None),
        EventFilterConfig::Expression(ExpressionFilterConfig(condition)) => {
            (FilterKind::Expression, Vec::new(), Some(condition))
        }
        EventFilterConfig::Timer(config) => (FilterKind::Timer(config), Vec::new(), None),
        EventFilterConfig::ShipOrder(config) => (FilterKind::ShipOrder(config), Vec::new(), None),
        EventFilterConfig::Cinematic(config) => (FilterKind::Cinematic(config), Vec::new(), None),
        EventFilterConfig::Conditional(ConditionalFilterConfig::Not(inner)) => {
            (FilterKind::Not, vec![*inner], None)
        }
        EventFilterConfig::Conditional(ConditionalFilterConfig::And(left, right)) => {
            (FilterKind::And, vec![*left, *right], None)
        }
        EventFilterConfig::Conditional(ConditionalFilterConfig::Or(left, right)) => {
            (FilterKind::Or, vec![*left, *right], None)
        }
    };
    let id = format!("{}_{ordinal}", filter_choice(&kind).stem());
    let node = commands
        .spawn((
            EditorNode,
            FilterNode { kind },
            NodeId(id.clone()),
            counter(operands.len() + usize::from(condition.is_some())),
            Name::new(format!("Filter Node {id}")),
            ChildOf(parent),
        ))
        .id();
    if let Some(condition) = condition {
        lift_condition(commands, node, 1, condition);
    }
    for (index, operand) in operands.into_iter().enumerate() {
        lift_filter(commands, node, ordinal_at(index), operand);
    }
    node
}

/// A condition, as the node tree that shows its shape.
fn lift_condition(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    condition: VariableConditionNode,
) -> Entity {
    let (kind, left, right) = match condition {
        VariableConditionNode::Equal(left, right) => (ExprKind::Equal, left, right),
        VariableConditionNode::LessThan(left, right) => (ExprKind::LessThan, left, right),
        VariableConditionNode::GreaterThan(left, right) => (ExprKind::GreaterThan, left, right),
    };
    let node = spawn_expression(commands, parent, ordinal, kind, 2);
    lift_expression(commands, node, 1, *left);
    lift_expression(commands, node, 2, *right);
    node
}

/// A value expression, as nodes.
///
/// A `Parens` is DROPPED on the way in: the tree draws the grouping the
/// brackets were there to say, and the lowering puts them back wherever the
/// authored form needs them. What comes back is the same tree; what does not
/// survive is a bracket that was never doing anything.
fn lift_expression(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    expression: VariableExpressionNode,
) -> Entity {
    match expression {
        VariableExpressionNode::Add(left, right) => {
            let node = spawn_expression(commands, parent, ordinal, ExprKind::Add, 2);
            lift_term(commands, node, 1, *left);
            lift_expression(commands, node, 2, *right);
            node
        }
        VariableExpressionNode::Subtract(left, right) => {
            let node = spawn_expression(commands, parent, ordinal, ExprKind::Subtract, 2);
            lift_term(commands, node, 1, *left);
            lift_expression(commands, node, 2, *right);
            node
        }
        VariableExpressionNode::Term(term) => lift_term(commands, parent, ordinal, term),
    }
}

fn lift_term(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    term: VariableTermNode,
) -> Entity {
    match term {
        VariableTermNode::Multiply(left, right) => {
            let node = spawn_expression(commands, parent, ordinal, ExprKind::Multiply, 2);
            lift_factor(commands, node, 1, *left);
            lift_term(commands, node, 2, *right);
            node
        }
        VariableTermNode::Divide(left, right) => {
            let node = spawn_expression(commands, parent, ordinal, ExprKind::Divide, 2);
            lift_factor(commands, node, 1, *left);
            lift_term(commands, node, 2, *right);
            node
        }
        VariableTermNode::Factor(factor) => lift_factor(commands, parent, ordinal, factor),
    }
}

fn lift_factor(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    factor: VariableFactorNode,
) -> Entity {
    match factor {
        VariableFactorNode::Parens(inner) => lift_expression(commands, parent, ordinal, *inner),
        VariableFactorNode::Query(query) => spawn_expression(
            commands,
            parent,
            ordinal,
            ExprKind::Query(QueryOperand::of(query)),
            0,
        ),
        leaf => {
            let value = VariableExpressionNode::new_term(VariableTermNode::new_factor(leaf));
            spawn_expression(
                commands,
                parent,
                ordinal,
                ExprKind::Value(ValueOperand { value }),
                0,
            )
        }
    }
}

/// One expression node, with room for the operands it is about to be given.
fn spawn_expression(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    kind: ExprKind,
    operands: usize,
) -> Entity {
    let id = format!("{}_{ordinal}", expr_choice(&kind).stem());
    commands
        .spawn((
            EditorNode,
            ExpressionNode { kind },
            NodeId(id.clone()),
            counter(operands),
            Name::new(format!("Expression Node {id}")),
            ChildOf(parent),
        ))
        .id()
}

fn lift_action(
    commands: &mut Commands,
    parent: Entity,
    ordinal: u32,
    action: EventActionConfig,
) -> Entity {
    let (kind, steps, value, choices) = match action {
        EventActionConfig::Sequence(config) => (
            ActionKind::Sequence(SequenceHead { key: config.key }),
            config.steps,
            None,
            Vec::new(),
        ),
        EventActionConfig::Cinematic(config) => (
            ActionKind::Cinematic(CinematicHead {
                key: config.key,
                skippable: config.skippable,
            }),
            config.steps,
            None,
            Vec::new(),
        ),
        EventActionConfig::VariableSet(config) => (
            ActionKind::VariableSet(VariableSetHead { key: config.key }),
            Vec::new(),
            Some(config.expression),
            Vec::new(),
        ),
        EventActionConfig::PickOne(config) => {
            (ActionKind::PickOne, Vec::new(), None, config.choices)
        }
        leaf => (ActionKind::Leaf(leaf), Vec::new(), None, Vec::new()),
    };
    let id = format!("{}_{ordinal}", action_choice(&kind).stem());
    let node = commands
        .spawn((
            EditorNode,
            ActionNode { kind },
            NodeId(id.clone()),
            counter(steps.len() + usize::from(value.is_some()) + choices.len()),
            Name::new(format!("Action Node {id}")),
            ChildOf(parent),
        ))
        .id();
    // Steps, a value and choices never meet - one action holds only one of
    // them - so each starts the ordinal space at one.
    if let Some(value) = value {
        lift_expression(commands, node, 1, value);
    }
    for (index, step) in steps.into_iter().enumerate() {
        lift_step(commands, node, ordinal_at(index), step);
    }
    for (index, choice) in choices.into_iter().enumerate() {
        lift_action(commands, node, ordinal_at(index), choice);
    }
    node
}

fn lift_step(
    commands: &mut Commands,
    sequence: Entity,
    ordinal: u32,
    step: SequenceStepConfig,
) -> Entity {
    let id = format!("step_{ordinal}");
    let node = commands
        .spawn((
            EditorNode,
            StepNode {
                after: step.after,
                deadline: step.deadline,
            },
            NodeId(id.clone()),
            counter(usize::from(step.until.is_some()) + step.actions.len()),
            Name::new(format!("Step Node {id}")),
            ChildOf(sequence),
        ))
        .id();
    let mut next = 0;
    if let Some(gate) = step.until {
        next += 1;
        lift_gate(commands, node, next, gate);
    }
    for action in step.actions {
        next += 1;
        lift_action(commands, node, next, action);
    }
    node
}

fn lift_gate(
    commands: &mut Commands,
    step: Entity,
    ordinal: u32,
    gate: SequenceGateConfig,
) -> Entity {
    let id = format!("gate_{ordinal}");
    let node = commands
        .spawn((
            EditorNode,
            GateNode { trigger: gate.name },
            NodeId(id.clone()),
            counter(gate.filters.len()),
            Name::new(format!("Gate Node {id}")),
            ChildOf(step),
        ))
        .id();
    for (index, filter) in gate.filters.into_iter().enumerate() {
        lift_filter(commands, node, ordinal_at(index), filter);
    }
    node
}

/// Read-only access to every node of the script.
///
/// One param rather than six at every call site: the lowering, the tree and
/// the inspector all walk the same subtree, and a caller that assembled its
/// own set would be a second answer to "what is under this node".
#[derive(SystemParam)]
pub(crate) struct ScriptNodes<'w, 's> {
    roots: Query<'w, 's, (Entity, &'static ChildOf), With<ScriptNode>>,
    children: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    ids: Query<'w, 's, &'static NodeId>,
    events: Query<'w, 's, &'static EventNode>,
    filters: Query<'w, 's, &'static FilterNode>,
    actions: Query<'w, 's, &'static ActionNode>,
    steps: Query<'w, 's, &'static StepNode>,
    gates: Query<'w, 's, &'static GateNode>,
    operands: Query<'w, 's, &'static ExpressionNode>,
    open: Query<'w, 's, (), With<Expanded>>,
}

impl ScriptNodes<'_, '_> {
    /// The script node of `scenario`, if it has one.
    pub(crate) fn root(&self, scenario: Entity) -> Option<Entity> {
        self.roots
            .iter()
            .find(|(_, owner)| owner.parent() == scenario)
            .map(|(node, _)| node)
    }

    /// Whether `node`'s children are drawn under it.
    pub(crate) fn expanded(&self, node: Entity) -> bool {
        self.open.contains(node)
    }

    /// Whether `node` is part of the script at all.
    ///
    /// The operands count: an Add pressed while an operator is marked has to
    /// climb out of the condition to the handler that holds it, and a node the
    /// climb does not recognise stops it before it starts.
    pub(crate) fn holds(&self, node: Entity) -> bool {
        self.events.contains(node)
            || self.filters.contains(node)
            || self.actions.contains(node)
            || self.steps.contains(node)
            || self.gates.contains(node)
            || self.operands.contains(node)
    }

    /// The node `node` hangs from.
    pub(crate) fn owner(&self, node: Entity) -> Option<Entity> {
        self.parents.get(node).ok().map(ChildOf::parent)
    }

    /// The id a script node was minted with.
    pub(crate) fn id(&self, node: Entity) -> Option<&str> {
        self.ids.get(node).ok().map(|id| id.0.as_str())
    }

    /// The handler `node` is, if it is one.
    pub(crate) fn event(&self, node: Entity) -> Option<&EventNode> {
        self.events.get(node).ok()
    }

    /// The filter `node` is, if it is one.
    pub(crate) fn filter(&self, node: Entity) -> Option<&FilterNode> {
        self.filters.get(node).ok()
    }

    /// The action `node` is, if it is one.
    pub(crate) fn action(&self, node: Entity) -> Option<&ActionNode> {
        self.actions.get(node).ok()
    }

    /// The sequence step `node` is, if it is one.
    pub(crate) fn step(&self, node: Entity) -> Option<&StepNode> {
        self.steps.get(node).ok()
    }

    /// The gate `node` is, if it is one.
    /// The expression node `node` is, if it is one.
    pub(crate) fn expression(&self, node: Entity) -> Option<&ExpressionNode> {
        self.operands.get(node).ok()
    }

    pub(crate) fn gate(&self, node: Entity) -> Option<&GateNode> {
        self.gates.get(node).ok()
    }

    /// The children of `node` that hold `T`, in AUTHORED order.
    ///
    /// By ordinal and nothing else: the stem sorts `objective_1` beside
    /// `objective_3` and puts `story_2` after both, which for an action list
    /// is a different scenario than the one that was written.
    fn ordered<T: Component>(&self, node: Entity, has: &Query<&'static T>) -> Vec<Entity> {
        let Ok(children) = self.children.get(node) else {
            return Vec::new();
        };
        let mut found: Vec<(u64, Entity)> = children
            .iter()
            .filter(|child| has.contains(*child))
            .filter_map(|child| Some((id_order(&self.ids.get(child).ok()?.0).1, child)))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, child)| child).collect()
    }

    /// The handlers of `scenario`, in authored order.
    pub(crate) fn events_of(&self, scenario: Entity) -> Vec<Entity> {
        let Some(script) = self.root(scenario) else {
            return Vec::new();
        };
        self.ordered(script, &self.events)
    }

    /// The filters under `node` - a handler's, or a gate's.
    pub(crate) fn filters_of(&self, node: Entity) -> Vec<Entity> {
        self.ordered(node, &self.filters)
    }

    /// The actions under `node` - a handler's, a step's, or a pick's choices.
    pub(crate) fn actions_of(&self, node: Entity) -> Vec<Entity> {
        self.ordered(node, &self.actions)
    }

    /// The steps of a sequence action.
    pub(crate) fn steps_of(&self, node: Entity) -> Vec<Entity> {
        self.ordered(node, &self.steps)
    }

    /// The operands under `node`, in left-to-right order: an operator's two,
    /// an expression filter's one condition, a value's none.
    pub(crate) fn operands_of(&self, node: Entity) -> Vec<Entity> {
        self.ordered(node, &self.operands)
    }

    /// A step's gate, if it waits for one.
    pub(crate) fn gate_of(&self, node: Entity) -> Option<Entity> {
        self.ordered(node, &self.gates).first().copied()
    }

    /// Every name the script uses, walked off the NODES.
    ///
    /// Off the nodes rather than off [`lower`](Self::lower) because the panel
    /// asks this every frame a reference row is up: the lowering would clone
    /// the whole script to answer a question about its strings.
    pub(crate) fn names(&self, scenario: Entity) -> NamedIds {
        let mut ids = NamedIds::default();
        if let Some(root) = self.root(scenario) {
            self.gather_names(root, &mut ids);
        }
        ids
    }

    /// The names on `node` and on everything under it.
    fn gather_names(&self, node: Entity, ids: &mut NamedIds) {
        if let Some(config) = self
            .filter(node)
            .and_then(|filter| filter_config(&filter.kind))
        {
            collect(config, ids);
        }
        if let Some(action) = self.action(node) {
            // A scatter names a PREFIX and its template names the same prefix
            // as an id, which is the rule the lowering judges references by.
            if let ActionKind::Leaf(EventActionConfig::ScatterObjects(scatter)) = &action.kind {
                ids.prefixes.push(scatter.id_prefix.clone());
            }
            if let Some(config) = action_config(&action.kind) {
                collect(config, ids);
            }
        }
        let Ok(children) = self.children.get(node) else {
            return;
        };
        for &child in children {
            self.gather_names(child, ids);
        }
    }

    /// The whole script of `scenario`, as a handler list.
    pub(crate) fn lower(&self, scenario: Entity) -> Vec<ScenarioEventConfig> {
        self.events_of(scenario)
            .into_iter()
            .filter_map(|node| {
                let event = self.events.get(node).ok()?;
                Some(ScenarioEventConfig {
                    label: event.label.clone(),
                    position: event.position,
                    name: event.trigger,
                    once: event.once.as_deref().map(HandlerDesignId::from),
                    filters: self.lower_filters(node),
                    actions: self.lower_actions(node),
                })
            })
            .collect()
    }

    fn lower_filters(&self, node: Entity) -> Vec<EventFilterConfig> {
        self.filters_of(node)
            .into_iter()
            .filter_map(|child| self.lower_filter(child))
            .collect()
    }

    fn lower_filter(&self, node: Entity) -> Option<EventFilterConfig> {
        let filter = self.filters.get(node).ok()?;
        let mut operands = self.filters_of(node).into_iter();
        Some(match &filter.kind {
            FilterKind::Entity(config) => EventFilterConfig::Entity(config.clone()),
            FilterKind::Expression => EventFilterConfig::Expression(ExpressionFilterConfig(
                self.lower_condition(self.operands_of(node).into_iter().next()?)?,
            )),
            FilterKind::Timer(config) => EventFilterConfig::Timer(config.clone()),
            FilterKind::ShipOrder(config) => EventFilterConfig::ShipOrder(config.clone()),
            FilterKind::Cinematic(config) => EventFilterConfig::Cinematic(config.clone()),
            // A combinator with an operand missing is DROPPED rather than
            // guessed at: `Not` of nothing is not `Not` of anything, and a
            // half-built one that lowered to its own inner filter would invert
            // the handler it gates.
            FilterKind::Not => EventFilterConfig::Conditional(ConditionalFilterConfig::not(
                self.lower_filter(operands.next()?)?,
            )),
            FilterKind::And => EventFilterConfig::Conditional(ConditionalFilterConfig::and(
                self.lower_filter(operands.next()?)?,
                self.lower_filter(operands.next()?)?,
            )),
            FilterKind::Or => EventFilterConfig::Conditional(ConditionalFilterConfig::or(
                self.lower_filter(operands.next()?)?,
                self.lower_filter(operands.next()?)?,
            )),
        })
    }

    /// A condition node, back as the comparison it draws.
    ///
    /// Only a comparison can be a condition's root: an `+` where a `<` belongs
    /// is not a condition that is nearly right, so it lowers to nothing and
    /// takes its filter with it - the same refusal a combinator missing an
    /// operand makes.
    fn lower_condition(&self, node: Entity) -> Option<VariableConditionNode> {
        let expression = self.expression(node)?;
        let mut operands = self.operands_of(node).into_iter();
        let mut side = || self.lower_expression(operands.next()?);
        let (left, right) = (side()?, side()?);
        Some(match expression.kind {
            ExprKind::Equal => VariableConditionNode::new_equals(left, right),
            ExprKind::LessThan => VariableConditionNode::new_less_than(left, right),
            ExprKind::GreaterThan => VariableConditionNode::new_greater_than(left, right),
            _ => return None,
        })
    }

    /// A value node, back as an expression.
    fn lower_expression(&self, node: Entity) -> Option<VariableExpressionNode> {
        let expression = self.expression(node)?;
        let mut operands = self.operands_of(node).into_iter();
        Some(match expression.kind {
            // A COMPARISON is not a value. The panel never offers one where a
            // value belongs, so this is a state nothing can author - but the
            // three lowerings pass a kind none of them knows on to each other,
            // and a kind all three refuse would go round for ever.
            ExprKind::Equal | ExprKind::LessThan | ExprKind::GreaterThan => return None,
            ExprKind::Add => VariableExpressionNode::new_add(
                self.lower_term(operands.next()?)?,
                self.lower_expression(operands.next()?)?,
            ),
            ExprKind::Subtract => VariableExpressionNode::new_subtract(
                self.lower_term(operands.next()?)?,
                self.lower_expression(operands.next()?)?,
            ),
            ExprKind::Value(ref operand) => operand.value.clone(),
            _ => VariableExpressionNode::new_term(self.lower_term(node)?),
        })
    }

    /// The same node where a TERM belongs.
    ///
    /// A sum in a product's place is bracketed on the way out: the tree said
    /// `(a + b) * c` by hanging the sum under the product, and the grammar says
    /// it with the brackets the lifting dropped.
    fn lower_term(&self, node: Entity) -> Option<VariableTermNode> {
        let expression = self.expression(node)?;
        let mut operands = self.operands_of(node).into_iter();
        Some(match expression.kind {
            ExprKind::Multiply => VariableTermNode::new_multiply(
                self.lower_factor(operands.next()?)?,
                self.lower_term(operands.next()?)?,
            ),
            ExprKind::Divide => VariableTermNode::new_divide(
                self.lower_factor(operands.next()?)?,
                self.lower_term(operands.next()?)?,
            ),
            _ => VariableTermNode::new_factor(self.lower_factor(node)?),
        })
    }

    /// The same node where a FACTOR belongs.
    fn lower_factor(&self, node: Entity) -> Option<VariableFactorNode> {
        let expression = self.expression(node)?;
        Some(match expression.kind {
            // A leaf holds a whole expression because a builder may type one
            // into it, so it needs the brackets too - unless it is the single
            // factor it usually is, which would only gain a pair that says
            // nothing.
            ExprKind::Value(ValueOperand {
                value: VariableExpressionNode::Term(VariableTermNode::Factor(ref factor)),
            }) => factor.clone(),
            ExprKind::Value(ref operand) => VariableFactorNode::new_parens(operand.value.clone()),
            ExprKind::Query(ref operand) => VariableFactorNode::new_query(operand.query()),
            _ => VariableFactorNode::new_parens(self.lower_expression(node)?),
        })
    }

    fn lower_actions(&self, node: Entity) -> Vec<EventActionConfig> {
        self.actions_of(node)
            .into_iter()
            .filter_map(|child| self.lower_action(child))
            .collect()
    }

    fn lower_action(&self, node: Entity) -> Option<EventActionConfig> {
        let action = self.actions.get(node).ok()?;
        Some(match &action.kind {
            ActionKind::Leaf(config) => config.clone(),
            // A value that does not lower takes its action with it, the same
            // refusal a combinator missing an operand makes: an assignment
            // with no right-hand side is not an assignment.
            ActionKind::VariableSet(head) => {
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: head.key.clone(),
                    expression: self
                        .lower_expression(self.operands_of(node).into_iter().next()?)?,
                })
            }
            ActionKind::PickOne => EventActionConfig::PickOne(PickOneActionConfig {
                choices: self.lower_actions(node),
            }),
            ActionKind::Sequence(head) => EventActionConfig::Sequence(SequenceActionConfig {
                key: head.key.clone(),
                steps: self
                    .steps_of(node)
                    .into_iter()
                    .filter_map(|step| self.lower_step(step))
                    .collect(),
            }),
            ActionKind::Cinematic(head) => EventActionConfig::Cinematic(CinematicActionConfig {
                key: head.key.clone(),
                skippable: head.skippable,
                steps: self
                    .steps_of(node)
                    .into_iter()
                    .filter_map(|step| self.lower_step(step))
                    .collect(),
            }),
        })
    }

    fn lower_step(&self, node: Entity) -> Option<SequenceStepConfig> {
        let step = self.steps.get(node).ok()?;
        Some(SequenceStepConfig {
            after: step.after,
            deadline: step.deadline,
            until: self.gate_of(node).and_then(|gate| self.lower_gate(gate)),
            actions: self.lower_actions(node),
        })
    }

    fn lower_gate(&self, node: Entity) -> Option<SequenceGateConfig> {
        let gate = self.gates.get(node).ok()?;
        Some(SequenceGateConfig {
            name: gate.trigger,
            filters: self.lower_filters(node),
        })
    }
}

/// Every name a handler uses, sorted by what the field said it names.
///
/// The object lists are the ones the lowering JUDGES a handler by - a
/// reference nothing spawns drops the handler - and the rest are what the
/// panel offers a builder who is filling one of these fields in.
#[derive(Debug, Default)]
pub(crate) struct NamedIds {
    /// Ids the handler expects something else to have spawned.
    pub(crate) referenced: Vec<String>,
    /// Ids the handler itself puts on the board.
    pub(crate) declared: Vec<String>,
    /// Id PREFIXES a scatter puts on the board, which satisfy any reference
    /// that starts with one. An UNFILLED prefix rides along like any other
    /// string - [`object_reference_resolves`] is what refuses it, so every
    /// surface refuses it the same way.
    pub(crate) prefixes: Vec<String>,
    /// Scenario variable keys.
    pub(crate) variables: Vec<String>,
    /// Scenario-local timer keys.
    pub(crate) timers: Vec<String>,
    /// HUD objective ids.
    pub(crate) objectives: Vec<String>,
    /// Other scenarios, by registered id.
    pub(crate) scenarios: Vec<String>,
    /// Cinematic keys, declared by a `Cinematic` head and referenced by the
    /// filter that catches its ending.
    pub(crate) cinematics: Vec<String>,
    /// HUD readout slots, minted by the first readout that names one.
    pub(crate) hud_slots: Vec<String>,
}

/// What one handler names.
pub(crate) fn named_ids(event: &ScenarioEventConfig) -> NamedIds {
    let mut ids = NamedIds::default();
    for filter in &event.filters {
        walk_filter_names(filter, &mut ids);
    }
    for action in &event.actions {
        action.walk(&mut |action| {
            if let EventActionConfig::ScatterObjects(scatter) = action {
                ids.prefixes.push(scatter.id_prefix.clone());
            }
            if let Some(config) = action.payload() {
                collect(config, &mut ids);
            }
        });
        action.walk_filters(&mut |filter| walk_filter_names(filter, &mut ids));
    }
    ids
}

/// The ids one filter names, combinators walked through.
fn walk_filter_names(filter: &EventFilterConfig, ids: &mut NamedIds) {
    match filter {
        EventFilterConfig::Entity(config) => collect(config, ids),
        EventFilterConfig::Timer(config) => collect(config, ids),
        EventFilterConfig::ShipOrder(config) => collect(config, ids),
        EventFilterConfig::Cinematic(config) => collect(config, ids),
        EventFilterConfig::Expression(_) => {}
        EventFilterConfig::Conditional(conditional) => match conditional {
            ConditionalFilterConfig::Not(inner) => walk_filter_names(inner, ids),
            ConditionalFilterConfig::And(left, right)
            | ConditionalFilterConfig::Or(left, right) => {
                walk_filter_names(left, ids);
                walk_filter_names(right, ids);
            }
        },
    }
}

/// Sort one config's named ids into the two lists.
///
/// The walk is [`nova_scenario`]'s, the same one the content lint resolves its
/// references through: what a string names is answered once, by the field.
fn collect(config: &dyn PartialReflect, ids: &mut NamedIds) {
    walk_names(config, &mut |named| {
        if named.text.is_empty() {
            return;
        }
        let text = named.text.to_string();
        match named.names {
            // A binding answers from the event at runtime: it names no spawn.
            Names::Object if payload_binding(&text).is_some() => {}
            Names::Object => ids.referenced.push(text),
            Names::NewObject => ids.declared.push(text),
            Names::Variable => ids.variables.push(text),
            Names::Timer => ids.timers.push(text),
            Names::Objective => ids.objectives.push(text),
            Names::Scenario => ids.scenarios.push(text),
            Names::Cinematic => ids.cinematics.push(text),
            Names::HudSlot => ids.hud_slots.push(text),
            // An order key and a section id are not document-wide names: the
            // key is minted by the helm action that installs the order, and
            // the section id only means anything inside the ship named beside
            // it. Neither belongs in a list the whole document offers.
            Names::Order | Names::Section => {}
        }
    });
}

/// A named filter kind, for the panel row that switches between them.
fn named_filter(label: &str) -> Option<FilterChoice> {
    FilterChoice::ALL
        .into_iter()
        .find(|choice| choice.label() == label)
}

/// A named action kind, for the panel row that switches between them.
fn named_action(label: &str) -> Option<ActionChoice> {
    ActionChoice::ALL
        .into_iter()
        .find(|choice| choice.label() == label)
}

/// A named expression kind, for the panel row that switches between them. The
/// label is the SYMBOL, which is what the row shows.
fn named_expression(label: &str) -> Option<ExprChoice> {
    ExprChoice::ALL
        .into_iter()
        .find(|choice| choice.label() == label)
}

/// Make `node` the filter or action `label` names.
///
/// Through the WORLD rather than a system's queries: the swap reads a node's
/// kind, writes it, renames the node and despawns the children the old kind
/// owned, and a system holding `&mut FilterNode` beside the `&NodeId` and
/// `&Children` it needs to do that is three conflicting queries.
pub(crate) fn retype_script_node(world: &mut World, node: Entity, label: &str) {
    if world.get::<FilterNode>(node).is_some() {
        if let Some(choice) = named_filter(label) {
            retype_filter(world, node, choice);
        }
        return;
    }
    if world.get::<ActionNode>(node).is_some() {
        if let Some(choice) = named_action(label) {
            retype_action(world, node, choice);
        }
        return;
    }
    if world.get::<ExpressionNode>(node).is_some() {
        if let Some(choice) = named_expression(label) {
            retype_expression(world, node, choice);
        }
    }
}

/// Switch a filter to another kind, keeping the operands the new kind holds.
///
/// `And` to `Or` keeps both, `And` to `Not` keeps the first, and any of them to
/// a leaf keeps none: an operand a filter cannot hold is a node with no row and
/// no way back to one. The CONFIG is not kept - an entity filter's id means
/// nothing to a timer filter - so the new kind arrives stock.
fn retype_filter(world: &mut World, node: Entity, choice: FilterChoice) {
    let Some(mut filter) = world.get_mut::<FilterNode>(node) else {
        return;
    };
    let was = filter_choice(&filter.kind);
    if was == choice {
        return;
    }
    filter.kind = choice.stock();
    rename(world, node, "Filter", choice.stem());
    // A CONDITION is not an operand: an expression filter's one child is a
    // tree of its own, and neither the kind it came from nor the one it is
    // going to can hold it. Either side of that line keeps nothing.
    let expression = was == FilterChoice::Expression || choice == FilterChoice::Expression;
    drop_children(world, node, if expression { 0 } else { choice.operands() });
    if choice == FilterChoice::Expression {
        let stock = VariableConditionNode::new_equals(number(0.0), number(0.0));
        let mut commands = world.commands();
        lift_condition(&mut commands, node, 1, stock);
        world.flush();
        open_up(world, node);
        open_down(world, node);
    }
}

/// Switch an expression node to another operator, or to a value.
///
/// The operands are KEPT where the new kind still takes them - `==` to `<` is
/// the same two sides compared differently - and a kind that takes operands it
/// has not got is given fresh ones, so an operator always has something to
/// lower. Switching to a value drops them: what a value holds is its own text.
fn retype_expression(world: &mut World, node: Entity, choice: ExprChoice) {
    let Some(mut expression) = world.get_mut::<ExpressionNode>(node) else {
        return;
    };
    if expr_choice(&expression.kind) == choice {
        return;
    }
    expression.kind = choice.stock();
    rename(world, node, "Expression", choice.stem());
    drop_children(world, node, choice.operands());
    let held = expression_children(world, node).len();
    if held == choice.operands() {
        return;
    }
    for _ in held..choice.operands() {
        let ordinal = next_ordinal(world, node);
        let mut commands = world.commands();
        lift_expression(&mut commands, node, ordinal, number(0.0));
        world.flush();
    }
    open_up(world, node);
}

/// Open `node` and every operand under it, so a condition just minted arrives
/// as the rows it is made of rather than as one shut caret.
fn open_down(world: &mut World, node: Entity) {
    world.entity_mut(node).insert(Expanded);
    for child in expression_children(world, node) {
        open_down(world, child);
    }
}

/// Open `node` and everything above it, so children just minted have rows.
///
/// The same rule the Add menu keeps: a node the tree cannot draw is a node the
/// selection drops, and a condition that appears folded up inside the row that
/// was just switched reads as the switch having done nothing.
fn open_up(world: &mut World, node: Entity) {
    let mut open = Some(node);
    while let Some(at) = open {
        world.entity_mut(at).insert(Expanded);
        open = world.get::<ChildOf>(at).map(ChildOf::parent);
    }
}

/// The children of `node` that are expression nodes, in authored order.
fn expression_children(world: &World, node: Entity) -> Vec<Entity> {
    let Some(children) = world.get::<Children>(node) else {
        return Vec::new();
    };
    let mut found: Vec<(u64, Entity)> = children
        .iter()
        .filter(|child| world.get::<ExpressionNode>(*child).is_some())
        .filter_map(|child| Some((id_order(&world.get::<NodeId>(child)?.0).1, child)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, child)| child).collect()
}

/// Switch an action to another kind.
///
/// NOTHING survives the switch. A sequence's beats were the sequence and a
/// variable set's expression was the value it wrote, so neither means anything
/// to the kind arriving - and the kind arriving brings the children it needs.
fn retype_action(world: &mut World, node: Entity, choice: ActionChoice) {
    let rocks = world.get_resource::<RockDesigns>().cloned();
    let Some(mut action) = world.get_mut::<ActionNode>(node) else {
        return;
    };
    if action_choice(&action.kind) == choice {
        return;
    }
    action.kind = choice.stock(rocks.as_ref());
    rename(world, node, "Action", choice.stem());
    drop_children(world, node, 0);
    // A variable set arrives WRITING something, for the reason an expression
    // filter arrives comparing something: an assignment with no value is an
    // action the next save would drop.
    if choice == ActionChoice::VariableSet {
        let mut commands = world.commands();
        lift_expression(&mut commands, node, 1, number(0.0));
        world.flush();
    }
}

/// Rename a node to the stem its new kind is called by, keeping its ordinal.
///
/// The ordinal is what the lowering SORTS by, so it survives; the stem is what
/// the row reads, so it changes. A filter switched from `entity_2` to `timer_2`
/// stays the second filter of its handler.
fn rename(world: &mut World, node: Entity, kind: &str, stem: &str) {
    let Some(ordinal) = world
        .get::<NodeId>(node)
        .map(|id| split_ordinal(&id.0).1.to_string())
    else {
        return;
    };
    let id = if ordinal.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}_{ordinal}")
    };
    world
        .entity_mut(node)
        .insert((NodeId(id.clone()), Name::new(format!("{kind} Node {id}"))));
}

/// Despawn every child past the first `keep`, in authored order.
fn drop_children(world: &mut World, node: Entity, keep: usize) {
    let Some(children) = world.get::<Children>(node).map(|kids| kids.to_vec()) else {
        return;
    };
    let mut ordered: Vec<(u64, Entity)> = children
        .into_iter()
        .filter_map(|child| Some((id_order(&world.get::<NodeId>(child)?.0).1, child)))
        .collect();
    ordered.sort_unstable();
    for (_, child) in ordered.into_iter().skip(keep) {
        world.entity_mut(child).despawn();
    }
}

/// One script node, childless, under `parent`.
fn spawn_node<T: Component>(
    commands: &mut Commands,
    parent: Entity,
    kind: &str,
    id: NodeId,
    held: T,
) -> Entity {
    commands
        .spawn((
            EditorNode,
            held,
            Name::new(format!("{kind} Node {}", id.0)),
            id,
            NextChildOrdinal(0),
            ChildOf(parent),
        ))
        .id()
}

mod blocks;
pub(crate) use blocks::*;

#[cfg(test)]
mod tests;

/// The panel and the content lint read the SAME [`Names`] attributes, and the
/// stock values are the only place every action in the vocabulary exists as a
/// value - which is why this guard lives beside them rather than beside the
/// lint it is guarding.
#[cfg(test)]
mod name_coverage {
    use std::collections::HashSet;

    use nova_gameplay::prelude::{AssetRef, GameItems};
    use nova_scenario::prelude::*;
    use nova_ship::prelude::GameStyles;

    use super::{ActionChoice, ActionChoiceExt, ActionKind};

    /// Every object an action REFERENCES is resolved by the content lint.
    ///
    /// The invariant the fix bought: the lint reads the field attribute, so an
    /// action authored with a reference is checked without an arm of its own.
    /// `SetInfiniteAmmo` and `RefillAmmo` are why it is asserted - while the
    /// lint kept a list of action kinds, both named a ship, neither was on the
    /// list, and a dangling id in either linted green and then did nothing.
    ///
    /// Stock ids are all empty and nothing in a one-action scenario spawns
    /// anything, so every reference a stock config holds must come back
    /// unsatisfied. A count that falls short is an action the lint cannot see.
    #[test]
    fn every_object_an_action_names_is_resolved_by_the_lint() {
        for choice in ActionChoice::ALL {
            // Sequence, Cinematic, VariableSet and PickOne start life as HEADS
            // whose innards are nodes beside them; none of the four names an
            // object.
            let ActionKind::Leaf(action) = choice.stock(Some(&crate::node::test_rocks())) else {
                continue;
            };
            let Some(payload) = action.payload() else {
                continue;
            };
            let mut referenced = 0usize;
            walk_names(payload, &mut |named| {
                if named.names == Names::Object {
                    referenced += 1;
                }
            });
            if referenced == 0 {
                continue;
            }

            let scenario = ScenarioConfig {
                description: "name coverage".to_string(),
                events: vec![ScenarioEventConfig {
                    label: None,
                    position: None,
                    name: EventConfig::OnStart,
                    once: None,
                    filters: Vec::new(),
                    actions: vec![action.clone()],
                }],
                ..ScenarioConfig::new(
                    "name_coverage".to_string(),
                    "Name coverage".to_string(),
                    AssetRef::default(),
                    ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
                )
            };
            let issues = lint_scenario(
                &scenario,
                &KnownSections::default(),
                &KnownShipDesigns::default(),
                &KnownStationDesigns::default(),
                &HashSet::new(),
                &GameItems::default(),
                &GameStyles::default(),
                &KnownAsteroidDesigns::default(),
            );
            let dangling = issues
                .iter()
                .filter(|issue| issue.message.contains("targets id '"))
                .count();
            assert_eq!(
                dangling,
                referenced,
                "{}: the config names {referenced} object(s), the lint resolved \
                 {dangling} of them: {issues:?}",
                choice.name()
            );
        }
    }
}
