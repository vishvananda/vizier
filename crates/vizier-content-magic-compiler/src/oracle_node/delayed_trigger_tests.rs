//! The general delayed trigger lowering (rule 603.7) and its refusals.

use super::{CompilePath, tests::probe_source};
use vizier_rules::{CaptureKind, Operation, ScheduleBoundaryKind, ScheduleStep, ValueType};

/// Compile one creature text and check its linked schedule.
fn scheduled(text: &str, boundary: ScheduleBoundaryKind, captures_source: bool) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Creature", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let registration = card
        .abilities
        .iter()
        .map(|ability| &ability.program)
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(operation,
                    Operation::ConstScheduleBoundary { value, .. } if *value == boundary)
            })
        })
        .expect("registration");
    assert_eq!(
        registration
            .captures
            .iter()
            .any(|capture| capture.kind == CaptureKind::SourceAtCreation),
        captures_source,
        "{text}"
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn refused(text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source("Creature", text);
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_err(), "{text}: {path:?}");
}

#[test]
fn an_attacking_or_blocking_source_is_captured_for_end_of_combat() {
    let end_of_combat = ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat);
    for text in [
        "Whenever this creature attacks or blocks, destroy it at end of combat.",
        "Whenever this creature attacks or blocks, remove a +1/+1 counter from it at end of combat.",
        "Whenever this creature attacks or blocks, put a -1/-1 counter on it at end of combat.",
        "When this creature blocks, return it to its owner's hand at end of combat.",
        "Whenever this creature deals damage, destroy it at end of combat.",
    ] {
        scheduled(text, end_of_combat, true);
    }
    // A damage trigger still has no input for a chosen target.
    refused(
        "Whenever this creature deals damage, return target creature to its owner's hand at end of combat.",
    );
}

/// The linked schema for this payload has no captures. The payload binds the
/// delayed trigger's own source.
#[test]
fn a_return_after_an_attack_or_block_reads_the_trigger_source() {
    scheduled(
        "When this creature attacks or blocks, return it to its owner's hand at end of combat.",
        ScheduleBoundaryKind::any(ScheduleStep::EndOfCombat),
        false,
    );
}

#[test]
fn a_body_without_an_object_captures_nothing() {
    scheduled(
        "When this creature enters, draw a card at the beginning of your next upkeep.",
        ScheduleBoundaryKind::controller(ScheduleStep::Upkeep),
        false,
    );
}

#[test]
fn an_unproved_boundary_creator_or_object_is_refused() {
    // The engine has no main phase schedule.
    refused("When this creature enters, draw a card at the beginning of your next main phase.");
    // "It" can be the card that the source became, which the capture of the
    // source does not name (rule 400.7e).
    refused(
        "Whenever this creature or another creature you control dies, return this creature to its owner's hand at end of combat.",
    );
}

#[test]
fn a_captured_source_is_one_target_input() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "Whenever this creature attacks or blocks, destroy it at end of combat.",
    );
    let (_, result) = compiler.compile_with_path(&source, &rules);
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.program.parameters.as_slice(),
        [source] if source.value_type == ValueType::Target
    )));
}
