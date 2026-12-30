//! The predicates an authored handler runs before it fires: entity identity,
//! boolean combinators over other filters, and variable expressions.
//!
//! Every variant implements the same `filter(world, info) -> bool` seam, so a
//! new filter kind is one enum arm plus one match arm and nothing else moves.
//!
//! Touch this module when adding a new way for a handler to decline an event.

use bevy::prelude::*;
use nova_events::prelude::*;

use crate::prelude::*;

/// Glob-import surface: `use nova_scenario::filters::prelude::*` brings the
/// scenario filter config types into scope.
pub mod prelude {
    pub use super::{
        CinematicFilterConfig, ConditionalFilterConfig, EntityFilterConfig, EventFilterConfig,
        ExpressionFilterConfig, ShipOrderFilterConfig, TimerFilterConfig,
    };
}

/// A filter that gates a handler: every filter on a handler must pass for its
/// actions to run. The RON `filters` list is a list of these variants.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EventFilterConfig {
    /// Match the event's primary entity and its other party by id/type name.
    Entity(EntityFilterConfig),
    /// Combine other filters with `Not` / `And` / `Or`.
    Conditional(ConditionalFilterConfig),
    /// Evaluate a variable condition against the scenario variables.
    Expression(ExpressionFilterConfig),
    /// Match a timer event by its scenario-local key.
    Timer(TimerFilterConfig),
    /// Match a completed scripted ship order by its key, ship, and kind.
    ShipOrder(ShipOrderFilterConfig),
    /// Match a cinematic event by the scene's key.
    Cinematic(CinematicFilterConfig),
}

impl EventFilter<NovaEventWorld> for EventFilterConfig {
    fn filter(&self, world: &NovaEventWorld, info: &GameEventInfo) -> bool {
        match self {
            EventFilterConfig::Entity(config) => config.filter(world, info),
            EventFilterConfig::Conditional(config) => config.filter(world, info),
            EventFilterConfig::Expression(config) => config.filter(world, info),
            EventFilterConfig::Timer(config) => config.filter(world, info),
            EventFilterConfig::ShipOrder(config) => config.filter(world, info),
            EventFilterConfig::Cinematic(config) => config.filter(world, info),
        }
    }
}

impl EventFilterConfig {
    /// Whether this filter can never pass for a cinematic event of the scene
    /// `key`, whatever the scenario's state is.
    pub fn rules_out_scene(&self, key: &str) -> bool {
        match self {
            EventFilterConfig::Cinematic(config) => config.key != key,
            EventFilterConfig::Conditional(ConditionalFilterConfig::Not(inner)) => {
                matches!(&**inner, EventFilterConfig::Cinematic(config) if config.key == key)
            }
            EventFilterConfig::Conditional(ConditionalFilterConfig::And(left, right)) => {
                left.rules_out_scene(key) || right.rules_out_scene(key)
            }
            EventFilterConfig::Conditional(ConditionalFilterConfig::Or(left, right)) => {
                left.rules_out_scene(key) && right.rules_out_scene(key)
            }
            EventFilterConfig::Entity(_)
            | EventFilterConfig::Expression(_)
            | EventFilterConfig::Timer(_)
            | EventFilterConfig::ShipOrder(_) => false,
        }
    }
}

/// Match the event's primary entity and its other party by id and/or type
/// name; every set field must match, unset fields match any.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EntityFilterConfig {
    /// Match the event's primary entity by its `EntityId`; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[reflect(@Names::Object)]
    pub id: Option<String>,
    /// Match the primary entity by its `EntityTypeName`; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub type_name: Option<String>,
    /// Match the other party's `EntityId` (which entity is "other" is
    /// per-event); unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[reflect(@Names::Object)]
    pub other_id: Option<String>,
    /// Match the other party's `EntityTypeName`; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub other_type_name: Option<String>,
}

impl EventFilter<NovaEventWorld> for EntityFilterConfig {
    fn filter(&self, _: &NovaEventWorld, info: &GameEventInfo) -> bool {
        let Some(data) = &info.data else {
            return false;
        };

        let mut result = true;
        match &self.id {
            Some(id) => {
                let Some(id_value) = data.get(ENTITY_ID_COMPONENT_NAME).and_then(|v| v.as_str())
                else {
                    return false;
                };

                result &= id_value == id
            }
            None => result &= true,
        }

        match &self.type_name {
            Some(type_name) => {
                let Some(type_name_value) = data
                    .get(ENTITY_TYPE_NAME_COMPONENT_NAME)
                    .and_then(|v| v.as_str())
                else {
                    return false;
                };

                result &= type_name_value == type_name
            }
            None => result &= true,
        }

        match &self.other_id {
            Some(other_id) => {
                let Some(other_id_value) = data
                    .get(ENTITY_OTHER_ID_COMPONENT_NAME)
                    .and_then(|v| v.as_str())
                else {
                    return false;
                };

                result &= other_id_value == other_id
            }
            None => result &= true,
        }

        match &self.other_type_name {
            Some(other_type_name) => {
                let Some(other_type_name_value) = data
                    .get(ENTITY_OTHER_TYPE_NAME_COMPONENT_NAME)
                    .and_then(|v| v.as_str())
                else {
                    return false;
                };

                result &= other_type_name_value == other_type_name
            }
            None => result &= true,
        }

        result
    }
}

/// Match an `OnTimerEnd` payload by timer key.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TimerFilterConfig {
    /// Scenario-local timer key to match.
    #[reflect(@Names::Timer)]
    pub key: String,
}

impl EventFilter<NovaEventWorld> for TimerFilterConfig {
    fn filter(&self, _: &NovaEventWorld, info: &GameEventInfo) -> bool {
        info.data
            .as_ref()
            .and_then(|data| data.get(TIMER_KEY_FIELD_NAME))
            .and_then(|value| value.as_str())
            .is_some_and(|key| key == self.key)
    }
}

/// Match a cinematic event by the scene's authored key.
///
/// Both cinematic events carry a key and nothing else, so a scenario running
/// two scenes tells their endings apart the way it tells two timers apart.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CinematicFilterConfig {
    /// Scenario-local cinematic key to match.
    #[reflect(@Names::Cinematic)]
    pub key: String,
}

impl EventFilter<NovaEventWorld> for CinematicFilterConfig {
    fn filter(&self, _: &NovaEventWorld, info: &GameEventInfo) -> bool {
        info.data
            .as_ref()
            .and_then(|data| data.get(CINEMATIC_KEY_FIELD_NAME))
            .and_then(|value| value.as_str())
            .is_some_and(|key| key == self.key)
    }
}

/// Match a completed scripted ship order by its authored key, the ship that
/// completed it, and which helm order it was; every set field must match,
/// unset fields match any.
///
/// The order's identity is read from its OWN payload fields, never from the
/// entity id or the timer key. Those name other things, and a cinematic that
/// gives one ship several orders is exactly where confusing them would fire
/// the wrong beat.
///
/// All three fields unset matches every completion in the scenario. That is a
/// choice an author can want - one handler logging the whole sequence - so it
/// is neither an error nor a warning.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShipOrderFilterConfig {
    /// Match the completed order's authored key; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[reflect(@Names::Order)]
    pub order: Option<String>,
    /// Match the `EntityId` of the ship that completed it; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[reflect(@Names::Object)]
    pub ship: Option<String>,
    /// Match which helm order completed; unset matches any.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub kind: Option<ShipOrderKind>,
}

impl EventFilter<NovaEventWorld> for ShipOrderFilterConfig {
    fn filter(&self, _: &NovaEventWorld, info: &GameEventInfo) -> bool {
        let Some(data) = &info.data else {
            return false;
        };
        let field = |name: &str| data.get(name).and_then(|value| value.as_str());

        // A set field with nothing to read is a MISMATCH, not a pass: the same
        // fails-closed rule the entity filter uses, so a handler waiting on a
        // named order is never woken by a payload that does not carry one.
        let matches = |wanted: Option<&str>, name: &str| match wanted {
            Some(wanted) => field(name) == Some(wanted),
            None => true,
        };

        matches(self.order.as_deref(), SHIP_ORDER_FIELD_NAME)
            && matches(self.ship.as_deref(), ENTITY_ID_COMPONENT_NAME)
            && matches(
                self.kind.map(ShipOrderKind::as_str),
                SHIP_ORDER_KIND_FIELD_NAME,
            )
    }
}

/// Combine other filters with boolean logic: `Not` / `And` / `Or`.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ConditionalFilterConfig {
    /// Passes when the inner filter does not.
    Not(Box<EventFilterConfig>),
    /// Passes when either inner filter passes.
    Or(Box<EventFilterConfig>, Box<EventFilterConfig>),
    /// Passes when both inner filters pass.
    And(Box<EventFilterConfig>, Box<EventFilterConfig>),
}

impl ConditionalFilterConfig {
    /// Build a `Not` combinator over one inner filter.
    pub fn not(inner: EventFilterConfig) -> Self {
        ConditionalFilterConfig::Not(Box::new(inner))
    }

    /// Build an `Or` combinator over two inner filters.
    pub fn or(left: EventFilterConfig, right: EventFilterConfig) -> Self {
        ConditionalFilterConfig::Or(Box::new(left), Box::new(right))
    }

    /// Build an `And` combinator over two inner filters.
    pub fn and(left: EventFilterConfig, right: EventFilterConfig) -> Self {
        ConditionalFilterConfig::And(Box::new(left), Box::new(right))
    }
}

impl EventFilter<NovaEventWorld> for ConditionalFilterConfig {
    fn filter(&self, world: &NovaEventWorld, info: &GameEventInfo) -> bool {
        match self {
            ConditionalFilterConfig::Not(inner) => !inner.filter(world, info),
            ConditionalFilterConfig::Or(left, right) => {
                left.filter(world, info) || right.filter(world, info)
            }
            ConditionalFilterConfig::And(left, right) => {
                left.filter(world, info) && right.filter(world, info)
            }
        }
    }
}

/// Evaluate a [`VariableConditionNode`] against the scenario variables and the
/// payload of the event being filtered (`event.<field>`); passes when it
/// yields true, and fails closed (false) on an evaluation error.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ExpressionFilterConfig(pub VariableConditionNode);

impl EventFilter<NovaEventWorld> for ExpressionFilterConfig {
    fn filter(&self, world: &NovaEventWorld, info: &GameEventInfo) -> bool {
        match self.0.evaluate(world, info) {
            Ok(result) => result,
            // NOT-SET-YET is the fails-closed contract working, not a fault. A
            // handler that asks `beat == 3` on every update asks it before the
            // action that first sets `beat` has ever run, so a healthy
            // `shakedown_run` boot raised NINETEEN of these - which is the
            // state that teaches a reader to ignore the word ERROR.
            //
            // It costs the typo case (`beeat == 3` reads false forever and says
            // nothing), and that detection belongs in `content lint`, which is
            // where every other runtime-string drift in this project is caught.
            // Until it lands, `RUST_LOG=nova=debug` shows these.
            //
            // A payload field the event does not carry reads the same way: the
            // lint refuses it at author time, so at run time it is one more
            // value that is not there.
            Err(
                e @ (VariableError::UndefinedVariable(_)
                | VariableError::UnavailableQuery(_)
                | VariableError::MissingEventField(_)),
            ) => {
                debug!("ExpressionFilterConfig: condition not evaluable yet: {e:?}");
                false
            }
            // A type mismatch or a zero divisor is authored wrongly and cannot
            // come right on a later frame.
            Err(e) => {
                error!("ExpressionFilterConfig: condition is malformed: {e:?}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use nova_events::prelude::{CommandsGameEventExt, EventHandler, GameEventsPlugin};
    use nova_gameplay::prelude::GameObjectives;

    use super::*;

    // These pin the filter/action semantics every data-driven scenario leans on
    // - the exact patterns shipped content composes (gate guards, kill
    // counters) - with SYNTHETIC handlers through the real dispatch. The
    // bridges that FIRE these events have their own pins (area.rs OnEnter,
    // asteroid.rs OnDestroyed); this module owns what happens after delivery.

    /// Headless dispatch rig: event plumbing only, no physics.
    fn dispatch_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app
    }

    /// Fire the scenario `OnDestroyed` for `id` - the same info the integrity
    /// bridge emits - and pump the handlers through.
    fn destroy(app: &mut App, id: &str) {
        let info = OnDestroyedEventInfo {
            id: id.to_string(),
            type_name: ASTEROID_TYPE_NAME.to_string(),
            controlled: false,
        };
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                commands.fire::<OnDestroyedEvent>(info.clone());
            })
            .expect("fire OnDestroyed");
        app.update();
        app.update();
    }

    /// An `OnDestroyed` handler from configs, built exactly as the loader
    /// builds one (`EventHandler::from` + `add_filter`/`add_action`).
    fn spawn_handler(
        app: &mut App,
        filters: Vec<EventFilterConfig>,
        actions: Vec<EventActionConfig>,
    ) {
        let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnDestroyed);
        for filter in filters {
            handler.add_filter(filter);
        }
        for action in actions {
            handler.add_action(action);
        }
        app.world_mut().spawn(handler);
    }

    fn id_filter(id: &str) -> EventFilterConfig {
        EventFilterConfig::Entity(EntityFilterConfig {
            id: Some(id.to_string()),
            ..Default::default()
        })
    }

    /// `<name> == <n>` as the AST the RON authors (`Expression((Equal(..)))`).
    fn var_equals(name: &str, n: f64) -> EventFilterConfig {
        EventFilterConfig::Expression(ExpressionFilterConfig(VariableConditionNode::new_equals(
            var_expr(name),
            num_expr(n),
        )))
    }

    fn var_expr(name: &str) -> VariableExpressionNode {
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_name(name),
        ))
    }

    fn num_expr(n: f64) -> VariableExpressionNode {
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_literal(VariableLiteral::Number(n)),
        ))
    }

    /// `key = <expression>` action.
    fn set_action(key: &str, expression: VariableExpressionNode) -> EventActionConfig {
        EventActionConfig::VariableSet(VariableSetActionConfig {
            key: key.to_string(),
            expression,
        })
    }

    fn set_number(app: &mut App, key: &str, n: f64) {
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable(key.to_string(), VariableLiteral::Number(n));
    }

    fn number(app: &App, key: &str) -> Option<f64> {
        match app.world().resource::<NovaEventWorld>().get_variable(key) {
            Some(VariableLiteral::Number(n)) => Some(*n),
            _ => None,
        }
    }

    /// A handler's filters must ALL pass (the gate-guard pattern: entity id
    /// AND `gate == N`); either side alone must keep the action inert. The
    /// unfiltered probe proves every dispatch was delivered.
    #[test]
    fn entity_and_expression_filters_must_both_pass() {
        let mut app = dispatch_app();
        set_number(&mut app, "gate", 0.0);
        set_number(&mut app, "advanced", 0.0);
        set_number(&mut app, "probe", 0.0);

        spawn_handler(
            &mut app,
            vec![id_filter("gate_1"), var_equals("gate", 1.0)],
            vec![set_action("advanced", num_expr(1.0))],
        );
        // Delivery probe: counts EVERY OnDestroyed, no filters.
        spawn_handler(
            &mut app,
            vec![],
            vec![set_action(
                "probe",
                VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name("probe")),
                    num_expr(1.0),
                ),
            )],
        );

        // Right id, wrong state.
        destroy(&mut app, "gate_1");
        assert_eq!(number(&app, "probe"), Some(1.0), "delivery guard");
        assert_eq!(
            number(&app, "advanced"),
            Some(0.0),
            "the expression guard must hold the action while gate != 1"
        );

        // Wrong id, right state.
        set_number(&mut app, "gate", 1.0);
        destroy(&mut app, "other_object");
        assert_eq!(number(&app, "probe"), Some(2.0), "delivery guard");
        assert_eq!(
            number(&app, "advanced"),
            Some(0.0),
            "the entity filter must hold the action for a non-matching id"
        );

        // Right id, right state.
        destroy(&mut app, "gate_1");
        assert_eq!(number(&app, "probe"), Some(3.0), "delivery guard");
        assert_eq!(
            number(&app, "advanced"),
            Some(1.0),
            "with every filter passing the action must run"
        );
    }

    /// An expression over an UNDEFINED variable fails closed (Err -> false):
    /// the reason shipped content must seed its variables in OnStart, and a
    /// missing seed soft-locks instead of misfiring.
    #[test]
    fn expression_filter_fails_closed_on_an_undefined_variable() {
        let mut app = dispatch_app();
        set_number(&mut app, "fired", 0.0);
        set_number(&mut app, "probe", 0.0);

        // `gate` is never defined.
        spawn_handler(
            &mut app,
            vec![id_filter("gate_1"), var_equals("gate", 1.0)],
            vec![set_action("fired", num_expr(1.0))],
        );
        spawn_handler(&mut app, vec![], vec![set_action("probe", num_expr(1.0))]);

        destroy(&mut app, "gate_1");
        assert_eq!(
            number(&app, "probe"),
            Some(1.0),
            "delivery guard: the event reached the handlers"
        );
        assert_eq!(
            number(&app, "fired"),
            Some(0.0),
            "an undefined variable in the guard must fail closed, not run the action"
        );
    }

    /// `n = n + 1` accumulates across events (the kill-counter pattern).
    #[test]
    fn variable_set_increment_accumulates_across_events() {
        let mut app = dispatch_app();
        set_number(&mut app, "destroyed", 0.0);

        spawn_handler(
            &mut app,
            vec![id_filter("target")],
            vec![set_action(
                "destroyed",
                VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name("destroyed")),
                    num_expr(1.0),
                ),
            )],
        );

        destroy(&mut app, "target");
        assert_eq!(number(&app, "destroyed"), Some(1.0));
        destroy(&mut app, "target");
        assert_eq!(
            number(&app, "destroyed"),
            Some(2.0),
            "each matching event must re-evaluate the expression against the current value"
        );
    }

    /// A trade, as `track_ship_inventory_reports` fires one.
    fn trade(app: &mut App, item: &str, price_cr: u32) {
        let info = TradedEventInfo {
            id: "trader".to_string(),
            other_id: "miner".to_string(),
            other_type_name: SPACESHIP_TYPE_NAME.to_string(),
            trade: ItemTradeType::Sell,
            item: item.to_string(),
            count: 1,
            price_cr,
        };
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                commands.fire::<OnTradedEvent>(info.clone());
            })
            .expect("fire OnTraded");
        app.update();
        app.update();
    }

    /// `event.<field>` is how a handler tells two firings of one event apart
    /// by what they carry: a string field against a string, a numeric field
    /// against a number, and the field itself as a value an action stores.
    #[test]
    fn an_expression_filter_passes_and_blocks_on_a_payload_string_and_number() {
        let mut app = dispatch_app();
        set_number(&mut app, "ore_sales", 0.0);
        set_number(&mut app, "big_sales", 0.0);

        let count = |key: &str| {
            set_action(
                key,
                VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    num_expr(1.0),
                ),
            )
        };
        let condition = |text: &str| {
            EventFilterConfig::Expression(ExpressionFilterConfig(text.parse().expect(text)))
        };

        let mut by_item = EventHandler::<NovaEventWorld>::from(EventConfig::OnTraded);
        by_item.add_filter(condition("event.item == \"base/StoneOre\""));
        by_item.add_action(count("ore_sales"));
        by_item.add_action(set_action(
            "last_price",
            "event.price_cr".parse().expect("parses"),
        ));
        app.world_mut().spawn(by_item);

        let mut by_price = EventHandler::<NovaEventWorld>::from(EventConfig::OnTraded);
        by_price.add_filter(condition("event.price_cr > 100"));
        by_price.add_action(count("big_sales"));
        app.world_mut().spawn(by_price);

        trade(&mut app, "base/IronOre", 40);
        assert_eq!(number(&app, "ore_sales"), Some(0.0), "another item");
        assert_eq!(number(&app, "big_sales"), Some(0.0), "a small price");

        trade(&mut app, "base/StoneOre", 40);
        assert_eq!(number(&app, "ore_sales"), Some(1.0));
        assert_eq!(number(&app, "last_price"), Some(40.0));
        assert_eq!(number(&app, "big_sales"), Some(0.0));

        trade(&mut app, "base/IronOre", 250);
        assert_eq!(number(&app, "ore_sales"), Some(1.0));
        assert_eq!(number(&app, "big_sales"), Some(1.0));
    }

    /// A field the payload does not carry fails closed, the way an unset
    /// variable does: the lint refuses it at author time, and a config that
    /// reached dispatch without the lint must not run its actions.
    #[test]
    fn an_expression_filter_fails_closed_on_a_field_the_payload_lacks() {
        let world = NovaEventWorld::default();
        let filter = ExpressionFilterConfig("event.reward_cr > 0".parse().expect("parses"));
        let info = GameEventInfo::from_data(OnDestroyedEventInfo {
            id: "rock".to_string(),
            type_name: ASTEROID_TYPE_NAME.to_string(),
            controlled: false,
        });
        assert!(!filter.filter(&world, &info));
        assert!(!filter.filter(&world, &GameEventInfo::default()));
    }

    /// Fire the ending of one scene, exactly as the sequence driver does.
    fn end_cinematic(app: &mut App, key: &str) {
        let info = CinematicEventInfo {
            key: key.to_string(),
        };
        app.world_mut()
            .run_system_once(move |mut commands: Commands| {
                commands.fire::<OnCinematicFinishedEvent>(info.clone());
            })
            .expect("fire OnCinematicFinished");
        app.update();
        app.update();
    }

    /// Two scenes in one scenario tell their endings apart by key, the way two
    /// timers do. What a scene owes the player - the camera back, the controls
    /// back - is authored on its own finish, so a handler that answered for
    /// the other scene's ending would hand the camera back in the middle of
    /// this one.
    #[test]
    fn a_cinematic_filter_answers_only_for_the_scene_it_names() {
        let mut app = dispatch_app();
        set_number(&mut app, "restored", 0.0);

        let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnCinematicFinished);
        handler.add_filter(EventFilterConfig::Cinematic(CinematicFilterConfig {
            key: "strike".to_string(),
        }));
        handler.add_action(set_action("restored", num_expr(1.0)));
        app.world_mut().spawn(handler);

        end_cinematic(&mut app, "quiet");
        assert_eq!(
            number(&app, "restored"),
            Some(0.0),
            "another scene's ending is not this handler's"
        );

        end_cinematic(&mut app, "strike");
        assert_eq!(number(&app, "restored"), Some(1.0));
    }

    /// A Timer filter is not a scene filter. Both payloads used to spell their
    /// key `key`, so a `Timer((key: "strike"))` hung on an
    /// `OnCinematicFinished` handler matched the SCENE's key and fired on the
    /// scene's ending - and it linted clean, because the key it names is a
    /// real timer somewhere in the scenario. `/create/filters/` promises the
    /// opposite: "It fails closed on every other event because those events
    /// carry no timer key."
    #[test]
    fn a_timer_filter_does_not_answer_a_cinematic_ending() {
        let mut app = dispatch_app();
        set_number(&mut app, "fired", 0.0);

        let mut handler = EventHandler::<NovaEventWorld>::from(EventConfig::OnCinematicFinished);
        handler.add_filter(EventFilterConfig::Timer(TimerFilterConfig {
            key: "strike".to_string(),
        }));
        handler.add_action(set_action("fired", num_expr(1.0)));
        app.world_mut().spawn(handler);

        end_cinematic(&mut app, "strike");
        assert_eq!(
            number(&app, "fired"),
            Some(0.0),
            "a timer filter must fail closed on a scene ending, whatever the scene is called"
        );
    }

    /// Fail closed, like every other filter here: an event with no key to read
    /// is a MISMATCH, never a wildcard. A scene-restore handler that fired on
    /// a payload it could not identify would take the camera off a scene that
    /// is still playing.
    #[test]
    fn a_cinematic_filter_with_no_key_to_read_does_not_match() {
        let world = NovaEventWorld::default();
        let filter = CinematicFilterConfig {
            key: "strike".to_string(),
        };
        assert!(!filter.filter(&world, &GameEventInfo::default()));
    }

    /// `event.<field> == "<text>"`, the filter a `.nova` global handler's
    /// `asteroid(id = ...)` lowers to.
    fn field_equals(field: &str, text: &str) -> ExpressionFilterConfig {
        let term = |factor| VariableExpressionNode::new_term(VariableTermNode::new_factor(factor));
        ExpressionFilterConfig(VariableConditionNode::new_equals(
            term(VariableFactorNode::new_event_field(field)),
            term(VariableFactorNode::new_literal(VariableLiteral::String(
                text.to_string(),
            ))),
        ))
    }

    /// A `.nova` rock's pulse has no ore to name, so its `OnMined` carries no
    /// `item`: a filter on `event.item` fails closed on it and still passes a
    /// RON rock's pulse. The `asteroid` key is the other way round.
    #[test]
    fn an_on_mined_item_filter_fails_closed_on_a_nova_pulse() {
        let world = NovaEventWorld::default();
        let pulse = |item: Option<&str>, asteroid: Option<&str>| {
            GameEventInfo::from_data(MinedEventInfo {
                id: "rock".to_string(),
                other_id: "player".to_string(),
                other_type_name: SPACESHIP_TYPE_NAME.to_string(),
                item: item.map(str::to_string),
                count: 3,
                asteroid: asteroid.map(str::to_string),
            })
        };
        let ron = pulse(Some("base/StoneOre"), None);
        let nova = pulse(None, Some("demo/rock"));

        let item = field_equals(ITEM_FIELD_NAME, "base/StoneOre");
        assert!(item.filter(&world, &ron));
        assert!(!item.filter(&world, &nova));
        let asteroid = field_equals("asteroid", "demo/rock");
        assert!(asteroid.filter(&world, &nova));
        assert!(!asteroid.filter(&world, &ron));
        assert!(!field_equals("asteroid", "demo/other").filter(&world, &nova));
    }
}
