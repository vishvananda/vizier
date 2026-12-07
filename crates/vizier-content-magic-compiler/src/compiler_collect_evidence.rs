//! Collect evidence is a mana-value threshold payment, independent of card identity.

use crate::{AbilityAst, ResolutionPaymentCostSpec, SourceTapCondition, TriggerPlayer};

pub use crate::compiler_reflexive::ReflexiveSpec;

pub(super) fn evidence_observer(
    spell: crate::SpellEffectSpec,
    syntax: &'static str,
    mechanic: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if !spell.additional_costs.is_empty()
        || spell.target_count_cost_increase.is_some()
        || spell.resolution_payment.is_some()
        || spell.resolution_sacrifice.is_some()
        || spell.resolution_object_choice.is_some()
        || spell.mode_choice.is_some()
        || spell.duration.is_some()
        || spell.casting_restriction.is_some()
        || spell.variable_mana_requirement.is_some()
        || spell.variable_maximum.is_some()
        || spell.variable_definition.is_some()
    {
        return None;
    }
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.step = None;
    trigger.event = crate::TriggerEventKind::EvidenceCollected;
    Some((
        crate::ability_spec::trigger_ast_with_targets(trigger, spell.targets, spell.effects),
        syntax,
        mechanic,
    ))
}

pub(crate) fn optional_evidence(
    step: crate::TriggerStep,
    scope: crate::TriggerControllerScope,
    attack: bool,
    minimum_mana_value: u16,
    reflexive: Option<ReflexiveSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(step, scope, SourceTapCondition::Any);
    if attack {
        trigger.step = None;
        trigger.event = crate::TriggerEventKind::AttackersDeclared;
        trigger.subject = crate::TriggerSubject::Source;
    }
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: ResolutionPaymentCostSpec::CollectEvidence {
            minimum_mana_value,
            reflexive,
        },
        payer: TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    (
        crate::ability_spec::trigger_ast(trigger, Vec::new()),
        "trigger.optional_collect_evidence",
        "collect_evidence.optional_action",
    )
}

#[cfg(test)]
#[path = "compiler_collect_evidence_tests.rs"]
pub(crate) mod tests;
