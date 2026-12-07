use crate::{AbilityAst, AbilityZone, CounterKind, TriggerControllerScope, TriggerSubject};

use super::{ZoneChangeTriggerParts, zone_change_effect_trigger_ast};

pub(crate) fn attached_damage_history_counter() -> AbilityAst {
    zone_change_effect_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason: crate::ZoneChangeReasonFilter::Any,
            permanent_types: vec![crate::PermanentType::Creature],
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::DamagedByAttachedSourceThisTurn,
        },
        None,
        crate::EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(CounterKind::PlusOnePlusOne),
            amount: crate::CounterChangeAmount::Fixed(1),
            recipient: crate::EffectRecipient::AttachedObject,
        }),
    )
}

#[cfg(test)]
#[path = "compiler_triggers_attached_damage_history_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::vampiric_embrace_compiles_and_renders_through_generic_owners();
}
