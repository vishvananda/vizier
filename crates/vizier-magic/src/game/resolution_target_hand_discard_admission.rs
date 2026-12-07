use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityTrait, ProgramId, SourceTapCondition, TargetPredicate,
    TriggerCapture, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramInvocations, ProgramKind, ValueType};

pub(super) fn supports(
    definition: &AbilityDefinition,
    id: ProgramId,
    program: &Program,
    invocations: &ProgramInvocations,
) -> Option<bool> {
    if !invocations
        .actions
        .iter()
        .any(|action| action.kind == ActionKind::TargetHandDiscardByChooser)
    {
        return None;
    }
    let attached_damage_player_discard = definition.kind == AbilityKind::Triggered
        && definition.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::Damage
                && trigger.subject == TriggerSubject::AttachedObject
                && trigger.object_filter == Some(TargetPredicate::Player)
                && trigger.captures == [TriggerCapture::DefendingPlayer]
        });
    if !attached_damage_player_discard {
        return None;
    }
    Some(
        definition.kind == AbilityKind::Triggered
            && definition.activation.is_none()
            && definition.programs.resolution == Some(id)
            && definition.mode_choice.is_none()
            && definition.targets.is_empty()
            && definition.resolution_sacrifice.is_none()
            && definition.resolution_payment.is_none()
            && definition.resolution_number_choice.is_none()
            && definition.resolution_object_choice.is_none()
            && definition.resolution_subgame.is_none()
            && definition
                .traits
                .contains(&AbilityTrait::UsesAttachedObject)
            && definition.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::Damage
                    && trigger.controller_scope == TriggerControllerScope::Any
                    && trigger.subject == TriggerSubject::AttachedObject
                    && trigger.object_filter == Some(TargetPredicate::Player)
                    && trigger.captures == [TriggerCapture::DefendingPlayer]
                    && trigger.additional_events.is_empty()
                    && trigger.step.is_none()
                    && trigger.source_tap_condition == SourceTapCondition::Any
                    && trigger.activation_cost_filter
                        == vizier_content_magic::TriggerActivationCostFilter::Any
                    && trigger.activation_kind_filter
                        == vizier_content_magic::TriggerActivationKindFilter::Any
                    && trigger.condition_program.is_none()
                    && trigger.intervening_condition.is_none()
                    && trigger.from_zone.is_none()
                    && trigger.to_zone.is_none()
                    && trigger.zone_change_reason
                        == vizier_content_magic::ZoneChangeReasonFilter::Any
                    && !trigger.exclude_source
                    && trigger.observation_condition.is_none()
            })
            && supports_program(program, invocations),
    )
}

fn supports_program(program: &Program, invocations: &ProgramInvocations) -> bool {
    let [player] = program.parameters.as_slice() else {
        return false;
    };
    if player.value_type != ValueType::Player || !program.captures.is_empty() {
        return false;
    }
    matches!(
        program.operations.as_slice(),
        [
            Operation::ConstInt { out: count, value: 2 },
            Operation::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser,
                inputs,
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                ..
            },
            Operation::Return,
        ] if program.kind == ProgramKind::TriggerResolution
            && inputs.as_slice() == [*player, *player, *count]
            && invocations.actions.len() == 1
    )
}
