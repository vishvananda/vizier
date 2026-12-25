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
