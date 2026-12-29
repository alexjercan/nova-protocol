//! Round-trip tests for the expression text syntax.

use crate::prelude::*;

fn expression_round_trips(text: &str) {
    let parsed: VariableExpressionNode = text.parse().expect(text);
    assert_eq!(parsed.to_string(), text, "expression '{text}'");
}

fn condition_round_trips(text: &str) {
    let parsed: VariableConditionNode = text.parse().expect(text);
    assert_eq!(parsed.to_string(), text, "condition '{text}'");
}

#[test]
fn every_shape_the_grammar_has_round_trips_through_its_text() {
    for text in [
        "score",
        "12",
        "-3.5",
        "true",
        "false",
        "\"a line\"",
        "scenario.elapsed",
        "entity(\"player_spaceship\").speed",
        "a + b",
        "a - b",
        "a * b",
        "a / b",
        "(a + b) * c",
        "a + b * c",
        "a - b - c",
        "scenario.elapsed / 60",
        "entity(\"player_spaceship\").speed * 2 + 1",
        "scenario.sector",
        "entity(\"player\").credits",
        "entity(\"player\").items(\"IronOre\")",
        "entity(\"player\").items(\"IronOre\") * 2 + entity(\"player\").credits",
        "event.reward_cr",
        "event.reward_cr * 2 + bonus",
    ] {
        expression_round_trips(text);
    }
    for text in [
        "picket_warden_awake == false",
        "scenario.elapsed > 90",
        "score < 10",
        "entity(\"player_spaceship\").speed > 50",
        "kills == 3",
        "scenario.sector == \"sector_0_n1_2\"",
        "entity(\"player\").credits > 500",
        "entity(\"player\").items(\"IronOre\") > 3",
        "event.kind == \"Recover\"",
        "event.reward_cr > 500",
    ] {
        condition_round_trips(text);
    }
}
