//! Numeric amplify compiles to a typed as-enters replacement, never a trigger.
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn amplify(multiplier: u32) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(crate::EffectSpec::ReplacementEffect(
            crate::ReplacementEffectSpec::Amplify { multiplier },
        )),
        "keyword.amplify",
        "amplify.entry",
    )
}

pub(super) fn program(multiplier: u32) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Amplify),
            Capability::PlayerDecision,
            Capability::RevealProposal,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: i64::from(multiplier),
            },
            Operation::ApplyAction {
                kind: ActionKind::Amplify,
                inputs: vec![incoming, count],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Amplify"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "amplify.entry")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Amplify requires its printed numeric multiplier".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_amplify_tests.rs"]
pub(crate) mod tests;
