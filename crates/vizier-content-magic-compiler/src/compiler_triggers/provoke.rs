//! Provoke composes an ordinary attack trigger, optional untap and blocking rule.
use crate::{AbilityAst, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec};
use vizier_rules::CapturedRuleKind;

pub(crate) fn provoke() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::DefendingPlayerCreature,
            )],
            effects(),
        ),
        "keyword.provoke",
        "keyword.provoke",
    )
}

fn effects() -> Vec<EffectSpec> {
    vec![
        EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::CreateRuleEffect {
            rule: CapturedRuleKind::BlockSourceIfAble,
            recipient: EffectRecipient::Target,
            duration: EffectDuration::UntilEndOfCombat,
        },
    ]
}

pub(crate) fn is_effects(candidate: &[EffectSpec]) -> bool {
    candidate == effects()
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered && is_effects(&spec.effects))
        .then(vizier_content_magic::provoke::resolution_program)
}

/// Redundant source metadata cannot replace a printed triggered ability.
pub(crate) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Provoke"))
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.provoke")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 7,
            detail: "Provoke requires its printed attack trigger".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests;
