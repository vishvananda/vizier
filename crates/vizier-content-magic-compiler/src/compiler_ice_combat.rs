use crate::{EffectRecipient, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep};
use vizier_rules::{ObjectRelationKind, Program};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered
        || spec.active_zones.as_slice() != [crate::AbilityZone::Battlefield]
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    let trigger = spec.trigger.as_ref()?;
    if trigger.event != crate::TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::EndOfCombat)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.subject != crate::TriggerSubject::Any
    {
        return None;
    }
    let [
        EffectSpec::ModifyRelatedObjects { counter, selector },
        EffectSpec::GiveAbility {
            recipient: EffectRecipient::Target,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if selector.subject != EffectRecipient::Source
        || selector.relation != ObjectRelationKind::CombatOpponent
        || !selector.filters.is_empty()
    {
        return None;
    }
    Some(vizier_content_magic::combat_counter_untap_program(*counter))
}
