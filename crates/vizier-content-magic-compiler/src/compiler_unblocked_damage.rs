use vizier_rules::Program;

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, PermanentType, SourceTapCondition, TargetChooser,
    TargetSpec, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject, UnblockedDamageAmount,
};

type ParsedTrigger = (AbilityAst, &'static str, &'static str);

pub(crate) fn source(amount: i64) -> ParsedTrigger {
    ability(
        TriggerSubject::Source,
        UnblockedDamageAmount::Fixed(amount),
        "trigger.source_unblocked_optional_damage_and_prevention",
        "combat.unblocked_optional_damage_prevention",
    )
}

pub(crate) fn attached(amount: i64) -> ParsedTrigger {
    ability(
        TriggerSubject::AttachedObject,
        UnblockedDamageAmount::PowerPlus(amount),
        "trigger.attached_unblocked_optional_power_damage_and_prevention",
        "combat.attached_unblocked_optional_power_damage_prevention",
    )
}

fn ability(
    subject: TriggerSubject,
    amount: UnblockedDamageAmount,
    syntax: &'static str,
    mechanic: &'static str,
) -> ParsedTrigger {
    let trigger = TriggerSpec {
        event: TriggerEventKind::AttackerUnblocked,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject,
        resolution_payment: None,
        resolution_sacrifice: None,
    };
    (
        crate::ability_spec::trigger_ast_with_targets(
            trigger,
            vec![TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: target_predicate(subject),
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            vec![EffectSpec::OptionalUnblockedDamage {
                amount,
                subject: if subject == TriggerSubject::AttachedObject {
                    EffectRecipient::AttachedObject
                } else {
                    EffectRecipient::Source
                },
            }],
        ),
        syntax,
        mechanic,
    )
}

fn target_predicate(subject: TriggerSubject) -> TargetSpecPredicate {
    if subject != TriggerSubject::AttachedObject {
        return TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]);
    }
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![PermanentType::Creature],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: crate::TargetSpecControllerRelation::Any,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: true,
        comparisons: Vec::new(),
    }
}

pub(crate) fn lower_effect(spec: &crate::AbilitySpec) -> Option<Program> {
    let amount = damage_amount(spec)?;
    Some(vizier_content_magic::attached_combat_power_damage_program::for_amount(amount))
}

pub(crate) fn damage_amount(spec: &crate::AbilitySpec) -> Option<UnblockedDamageAmount> {
    let trigger = spec.trigger.as_ref()?;
    let [EffectSpec::OptionalUnblockedDamage { amount, subject }] = spec.effects.as_slice() else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered
        && trigger.event == TriggerEventKind::AttackerUnblocked
        && matches!(
            (trigger.subject, subject),
            (TriggerSubject::Source, EffectRecipient::Source)
                | (
                    TriggerSubject::AttachedObject,
                    EffectRecipient::AttachedObject
                )
        ))
    .then_some(*amount)
}
