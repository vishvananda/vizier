use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityZone, ProgramId, TargetControllerRelation,
    TargetPredicate, TriggerConditionDefinition, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Program, ProgramInvocations, ProgramKind};

pub(super) fn supports_ability(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> bool {
    let activated = definition.kind == AbilityKind::Activated && definition.activation.is_some();
    let entry = definition.trigger.as_ref().filter(|trigger| {
        definition.kind == AbilityKind::Triggered
            && trigger.event == TriggerEventKind::ZoneChange
            && trigger.additional_events.is_empty()
            && trigger.subject == TriggerSubject::Source
            && trigger.from_zone.is_none()
            && trigger.to_zone == Some(AbilityZone::Battlefield)
            && matches!(
                trigger.intervening_condition,
                None | Some(TriggerConditionDefinition::SourceWasCast)
            )
    });
    let [target] = definition.targets.as_slice() else {
        return false;
    };
    let legal_target = match &target.predicate {
        TargetPredicate::SpellTypes(types) => {
            entry.is_some_and(|trigger| trigger.intervening_condition.is_none()) && types.len() == 2
        }
        TargetPredicate::SpellCharacteristics {
            required_types,
            controller: TargetControllerRelation::SourceController,
            excluding_abilities_from_other_sources: None,
        } => (activated || entry.is_some()) && required_types.len() == 2,
        _ => false,
    };
    legal_target
        && definition.programs.resolution == Some(id)
        && definition.mode_choice.is_none()
        && definition.resolution_sacrifice.is_none()
        && definition.resolution_object_choice.is_none()
        && definition.resolution_number_choice.is_none()
        && definition.resolution_payment.is_none()
        && definition.resolution_subgame.is_none()
        && program.kind == ProgramKind::Resolution
        && invocations.actions_are_isolated
        && invocations.actions.len() == 1
        && invocations.actions[0].kind == ActionKind::CopyTargetSpell
}
