//! Riot is an as-enters replacement, not a triggered ability.
use crate::{AbilityAst, EffectSpec, ReplacementEffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

pub(super) fn riot() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::ReplacementEffect(
            ReplacementEffectSpec::Riot,
        )),
        "keyword.riot",
        "riot.entry",
    )
}

pub(super) fn program() -> Program {
    let mut program = crate::compiler_stored_integer::lower_entry(
        vizier_content_magic::riot::COUNTER_CHOICE_SLOT,
        0,
        1,
    )
    .expect("bounded riot choice");
    program.kind = ProgramKind::Replacement;
    program
        .required_capabilities
        .remove(&Capability::CoreAction(
            ActionKind::ChooseEntryObjectInteger,
        ));
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::Riot));
    for operation in &mut program.operations {
        if let Operation::ApplyAction { kind, .. } = operation {
            *kind = ActionKind::Riot;
        }
    }
    program
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Riot"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "riot.entry")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 4,
            detail: "Riot requires its printed keyword clause".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_riot_tests.rs"]
pub(crate) mod tests;
