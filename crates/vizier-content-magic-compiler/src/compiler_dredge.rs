//! CR 702.52: a numbered graveyard draw replacement.
use crate::{AbilityAst, AbilityZone, EffectSpec, ReplacementEffectSpec};
use vizier_rules::{Operation, Program, ProgramKind, Register, RestrictionKind, ValueType};

pub(super) fn dredge(count: u32) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast_with_zones(
            EffectSpec::ReplacementEffect(ReplacementEffectSpec::Dredge { count }),
            vec![AbilityZone::Graveyard],
        ),
        "keyword.dredge",
        "dredge.draw_replacement",
    )
}

pub(super) fn program(count: u32) -> Program {
    let count_register = Register::new(0, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: std::collections::BTreeSet::default(),
        operations: vec![
            Operation::ConstInt {
                out: count_register,
                value: i64::from(count),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::Dredge,
                inputs: vec![count_register],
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
        .any(|keyword| keyword.eq_ignore_ascii_case("Dredge"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "dredge.draw_replacement")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Dredge requires its printed numeric value".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_dredge_tests.rs"]
pub(crate) mod tests;
