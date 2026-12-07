//! A Horror attached to this Aura dies and the Aura returns to its owner's hand.
use crate::{AbilityAst, AbilityZone, EffectSpec, TriggerControllerScope, TriggerSubject};

pub(crate) fn horror_return() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = crate::compiler_triggers::event_ast::zone_change_effect_trigger_ast(
        crate::compiler_triggers::event_ast::ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason: crate::ZoneChangeReasonFilter::DiesOrExiled,
            permanent_types: Vec::new(),
            controller_scope: TriggerControllerScope::Any,
            exclude_source: false,
            subject: TriggerSubject::AttachedObjectMatching,
        },
        None,
        EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
            object: crate::SourceMovementObject::Source,
            optional: false,
            destination: crate::ZoneMoveDestination::OwnerHand,
            followup: None,
        })),
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        unreachable!("zone change builder returns a triggered ability");
    };
    trigger.object_filter = Some(crate::TargetSpecPredicate::PermanentSubtype(
        "Horror".to_owned(),
    ));
    (
        ast,
        "trigger.attached_horror_dies_return_source",
        "trigger.attached_horror_return",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_death_return_is_filtered_to_a_horror_creature() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, if that creature was a Horror, return this card to its owner's hand.",
        );
        let ast = ability.ast;
        let spec = crate::AbilitySpec::from_ast(&ast);
        let trigger = spec.trigger.expect("typed trigger");
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObjectMatching);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype(
                "Horror".to_owned()
            ))
        );
    }
}
