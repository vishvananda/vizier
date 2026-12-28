//! Check the actual node loop independently of target announcement.
use super::super::sequence::{Continuation, Mode};
use super::{EvaluatedProposal, Operation, OrderedPlayers, PlayerId, ProgramEffect, RuntimeValue};
use crate::game::evaluator::EvaluationContinuationExt as _;
use vizier_content_magic_compiler::{
    OracleGrammarCompiler, default_ruleset, oracle_node::NodeAbility,
};

#[test]
fn player_union_deduplicates_and_scales_in_turn_order() {
    let source = serde_json::from_value(serde_json::json!({
        "oracle_id":"34b90d3e-f48c-41ff-b3e4-5cab7a9cd597",
        "name":"Secret Rendezvous", "layout":"normal", "mana_cost":"{1}{W}{W}",
        "type_line":"Sorcery", "oracle_text":"You and target opponent each draw three cards.",
        "keywords":[]
    }))
    .unwrap();
    let mut audit = OracleGrammarCompiler::shared()
        .unwrap()
        .audit_nodes(&source)
        .unwrap();
    let Some(NodeAbility::Spell(spell)) = audit.remove(0).lowered else {
        panic!("expected spell")
    };
    // Exercise the set even with equal bindings. The printed target
    // restriction is checked separately at the command boundary.
    let mut program = spell.program;
    program
        .operations
        .retain(|op| !matches!(op, Operation::ValidateTarget { .. }));
    program
        .required_capabilities
        .remove(&vizier_rules::Capability::TargetValidation);
    let ruleset = default_ruleset().unwrap();
    let verification = ruleset.verify(&program).unwrap();
    let run = |size: u32, left: u32, right: u32| {
        let players = OrderedPlayers((1..=size).rev().map(PlayerId).collect());
        let mut cursor = Continuation::new(
            &program,
            vec![
                RuntimeValue::Player(PlayerId(left)),
                RuntimeValue::Player(PlayerId(right)),
            ],
            verification.register_count,
            verification.worst_case_work,
        )
        .unwrap();
        let chunk = cursor
            .resume(&players, &ruleset, &program, Mode::Drain)
            .unwrap();
        assert!(chunk.complete && !chunk.fizzled);
        let expected = (1..=size)
            .rev()
            .filter(|&id| id == left || id == right)
            .map(|id| {
                ProgramEffect::Proposal(EvaluatedProposal::Draw {
                    player: PlayerId(id),
                    count: 3,
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(chunk.effects, expected);
        verification.worst_case_work - cursor.remaining_work()
    };
    run(3, 2, 2);
    run(3, 3, 1);
    let [small, medium, large] = [50, 200, 800].map(|size| run(size, 1, size));
    assert!(medium > small);
    assert_eq!(large - medium, 4 * (medium - small));
}
