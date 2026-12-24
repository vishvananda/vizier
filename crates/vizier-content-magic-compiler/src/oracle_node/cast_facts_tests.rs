use super::CompilePath;
use crate::TriggerConditionSpec;
use vizier_content_magic::{CastCostKind, CastFact, CastOrigin, CastOriginOwner, CastTest};
use vizier_rules::{HistoryReduction, IntegerComparison, Operation};

fn card(type_line: &str, keywords: &[&str], text: &str) -> crate::CardSource {
    let mut card = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000ca57", "name":"Cast Fact Probe",
        "layout":"normal", "mana_cost":"{1}{R}", "type_line":type_line,
        "oracle_text":text, "keywords":keywords
    });
    if type_line.starts_with("Creature") {
        card["power"] = "2".into();
        card["toughness"] = "2".into();
    }
    serde_json::from_value(card).unwrap()
}

fn compile(type_line: &str, keywords: &[&str], text: &str) -> crate::CompiledCard {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&card(type_line, keywords, text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    result.unwrap()
}

fn intervening(card: &crate::CompiledCard) -> Option<TriggerConditionSpec> {
    card.abilities.iter().find_map(|ability| {
        ability
            .spec
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.intervening_condition.clone())
    })
}

#[test]
fn entry_triggers_hold_the_cast_fact() {
    let compiled = compile(
        "Creature — Elemental",
        &[],
        "When this creature enters, if you cast it from your hand, you gain 3 life.",
    );
    let Some(TriggerConditionSpec::CastFact(test)) = intervening(&compiled) else {
        panic!("{:?}", intervening(&compiled));
    };
    assert!(!test.negated);
    assert!(
        matches!(
            test.fact,
            CastFact::Cast {
                origin: CastOrigin::Hand(CastOriginOwner::Controller),
                ..
            }
        ),
        "{test:?}"
    );
    let compiled = compile(
        "Creature — Goblin",
        &["Surge"],
        "Surge {R}\nWhen this creature enters, if its surge cost was paid, you gain 3 life.",
    );
    assert_eq!(
        intervening(&compiled),
        Some(TriggerConditionSpec::CastFact(CastTest {
            fact: CastFact::CostPaid(CastCostKind::Surge),
            negated: false,
        }))
    );
}

#[test]
fn you_cast_it_keeps_its_older_condition() {
    let compiled = compile(
        "Creature — Elemental",
        &[],
        "When this creature enters, if you cast it, you gain 3 life.",
    );
    assert_eq!(
        intervening(&compiled),
        Some(TriggerConditionSpec::SourceWasCast)
    );
}

#[test]
fn a_resolving_spell_queries_its_own_cast() {
    let compiled = compile(
        "Instant",
        &["Flashback"],
        "Draw a card. If this spell was cast from a graveyard, draw two cards instead.\nFlashback {3}{U}",
    );
    let operations = &compiled.abilities[0].program.operations;
    assert!(
        operations.iter().any(|operation| matches!(
            operation,
            vizier_rules::Operation::Query {
                kind: vizier_rules::QueryKind::SpellCastTest,
                ..
            }
        )),
        "{operations:?}"
    );
}

#[test]
fn an_entry_trigger_reads_the_place_of_its_spell() {
    let compiled = compile(
        "Creature — Cleric",
        &[],
        "When this creature enters, if it was the second spell you cast this turn, you gain 3 life.",
    );
    let program = compiled.abilities[0].condition_program.as_ref().unwrap();
    // The place of the source's spell among the casts of its controller this
    // turn equals two (rules 601.2i and 603.4).
    let place = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::CountMoves { out, moves, .. } = operation
                && moves.reduction == HistoryReduction::Position
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("place of the spell");
    let two = program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::ConstInt { out, value: 2 } = operation {
                Some(*out)
            } else {
                None
            }
        })
        .expect("the ordinal");
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::CompareInt { left, right, comparison: IntegerComparison::Equal, .. }
            if *left == place && *right == two
    )));
}

#[test]
fn facts_the_engine_does_not_record_are_refused() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    // A resolving spell has no read of its own place.
    let text = "Draw a card. If this spell was the second spell you cast this turn, draw a card.";
    let (_, result) = grammar.compile_with_path(&card("Instant", &[], text), &rules);
    assert!(result.is_err(), "{text}");
}

/// Rule 702.33c: the cast records which of two kicker costs was paid.
#[test]
fn the_kicker_that_a_condition_names_is_read() {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Kicker {G} and/or {1}{U}\nWhen this creature enters, if it was kicked with its {G} kicker, you gain 3 life.";
    let (_, result) =
        grammar.compile_with_path(&card("Creature — Wizard", &["Kicker"], text), &rules);
    assert!(result.is_ok(), "{text}: {result:?}");
}
