//! Single missing parts of the Oracle readings.

use vizier_rules::{Operation, Program, SelectorKind};

use super::tests::probe_source;

fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    result
        .map(|card| card.abilities[0].program.clone())
        .map_err(|error| format!("{error:?}"))
}

fn accepted(type_line: &str, text: &str) -> Program {
    let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

fn selects(operations: &[Operation], wanted: SelectorKind) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::Select { selector, .. } if *selector == wanted)
            || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(|block| selects(block, wanted))
    })
}

#[test]
fn a_choice_reads_the_filtered_union_of_two_card_piles() {
    let program = accepted(
        "Sorcery",
        "Target opponent reveals their hand. You choose a nonland card from that player's graveyard or hand and exile it.",
    );
    assert!(selects(&program.operations, SelectorKind::ObjectSetUnion));
}

#[test]
fn a_player_observer_names_the_cause_that_an_observer_can_test() {
    accepted(
        "Creature",
        "Whenever you become the target of a spell, you may untap this creature.",
    );
    // No observer reads the kind of an ability on the stack.
    let refused = compile(
        "Creature",
        "Whenever you become the target of an activated ability, you may untap this creature.",
    )
    .expect_err("an activated ability");
    assert!(
        refused.contains("kind or source of the targeting ability"),
        "{refused}"
    );
}

#[test]
fn a_move_of_every_counter_takes_no_kind() {
    fn loads_every_kind(operations: &[Operation]) -> bool {
        operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ConstInt { value, .. }
                    if *value == vizier_rules::EVERY_COUNTER_KIND
            ) || vizier_rules::register_flow::blocks(operation)
                .into_iter()
                .any(loads_every_kind)
        })
    }
    let program = accepted(
        "Instant",
        "Move all counters from target creature onto another target creature.",
    );
    assert!(loads_every_kind(&program.operations));
}
