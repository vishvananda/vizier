//! Conditions on what a player is or did this turn, and their near misses.
use super::CompilePath;
use vizier_rules::{Operation, PlayerFact, QueryKind};

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn reads(operations: &[Operation], fact: PlayerFact) -> bool {
    let selector = operations.iter().find_map(|operation| {
        if let Operation::ConstInt { out, value } = operation
            && *value == i64::from(fact.tag())
        {
            Some(*out)
        } else {
            None
        }
    });
    operations.iter().any(|operation| {
        if let Operation::Query {
            kind: QueryKind::PlayerFact,
            inputs,
            ..
        } = operation
        {
            return selector.is_some_and(|selector| inputs.contains(&selector));
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            return reads(then_operations, fact) || reads(else_operations, fact);
        }
        if let Operation::ForEach { operations, .. } = operation {
            return reads(operations, fact);
        }
        false
    })
}

#[test]
fn player_facts_lower_to_one_typed_query() {
    for (condition, fact) in [
        ("you're the monarch", PlayerFact::Monarch),
        ("you have the initiative", PlayerFact::Initiative),
        ("an opponent is the monarch", PlayerFact::Monarch),
        ("you descended this turn", PlayerFact::Descents),
        ("you discarded a card this turn", PlayerFact::CardsDiscarded),
        (
            "an opponent lost 3 or more life this turn",
            PlayerFact::LifeLost,
        ),
        (
            "you weren't the starting player",
            PlayerFact::StartingPlayer,
        ),
        (
            "you lost life last turn",
            PlayerFact::LifeLossEventsLastTurn,
        ),
        (
            "an opponent lost life last turn",
            PlayerFact::LifeLossEventsLastTurn,
        ),
    ] {
        let text = format!("At the beginning of your end step, if {condition}, draw a card.");
        let card = compile(&text).unwrap_or_else(|error| panic!("{condition}: {error}"));
        let found = card.abilities.iter().any(|ability| {
            ability
                .condition_program
                .as_ref()
                .is_some_and(|program| reads(&program.operations, fact))
        });
        assert!(found, "{condition}: {:?}", card.abilities);
    }
}

#[test]
fn facts_the_history_cannot_answer_still_refuse() {
    // The history holds the life that players lost last turn, not the life
    // that they gained.
    for condition in [
        "you gained life last turn",
        "an opponent gained life last turn",
    ] {
        let text = format!("At the beginning of your end step, if {condition}, draw a card.");
        assert!(compile(&text).is_err(), "{condition}");
    }
}
