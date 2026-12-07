//! Oracle flanking recognition and lowering through the combat-pair trigger owner.

use crate::{
    AbilityAst, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword,
    NumberExpr, PermanentType, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerStep, TriggerSubject,
};

pub(crate) fn validate_source_keyword(
    card: &crate::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card.keywords.iter().any(|keyword| keyword == "Flanking")
        && !abilities
            .iter()
            .any(|ability| ability.mechanic_id == "keyword.flanking")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 8,
            detail: "Flanking requires its printed combat trigger".to_owned(),
        });
    }
}

pub(crate) fn flanking() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::DeclareBlockers,
        TriggerControllerScope::Any,
        SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::CreatureBlocks;
    trigger.step = None;
    trigger.subject = TriggerSubject::CombatAttacker;
    trigger.object_filter = Some(TargetSpecPredicate::PermanentWithoutKeyword {
        required_types: vec![PermanentType::Creature],
        keyword: GrantedKeyword::Flanking,
    });
    (
        crate::ability_spec::trigger_ast_with_duration(
            trigger,
            vec![EffectSpec::Pump {
                power: NumberExpr::Constant(-1),
                toughness: NumberExpr::Constant(-1),
                recipient: EffectRecipient::ResolutionObject { index: 0 },
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "keyword.flanking",
        "keyword.flanking",
    )
}

pub(crate) fn contributions(spec: &AbilitySpec) -> Option<Vec<vizier_rules::Program>> {
    if spec.trigger.as_ref()?.event != crate::TriggerEventKind::CreatureBlocks {
        return None;
    }
    crate::compiler_observed_pump::lower(spec)?;
    Some(vec![
        crate::compiler_continuous_effect::captured_power_toughness_contribution(),
    ])
}

#[cfg(test)]
#[path = "compiler_flanking_tests.rs"]
pub(crate) mod tests;
