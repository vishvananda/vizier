use vizier_rules::Program;

use crate::{
    EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate, TriggerEventKind,
    TriggerSubject, UnblockedDamageAmount,
};

pub(crate) fn target_predicate(subject: TriggerSubject) -> TargetSpecPredicate {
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
