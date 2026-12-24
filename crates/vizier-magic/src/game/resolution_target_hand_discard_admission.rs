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
    // A whole-group procedure binds each player as their own chooser.
    // The whole-effect gate checks its frame and controller capture.
    if vizier_content_magic::decode_group_discard(program).is_some() {
        return None;
    }
    // A combat hit supplies the damaged player. Damage to the source
    // supplies only an amount and leaves the player bound to its controller.
    let trigger = definition.trigger.as_ref()?;
    let attached = trigger.subject == TriggerSubject::AttachedObject
        && trigger.captures == [TriggerCapture::DefendingPlayer];
    let source =
        trigger.subject == TriggerSubject::SourceCombatDamage && trigger.captures.is_empty();
    let received = trigger.subject == TriggerSubject::DamageRecipientSource
        && trigger.captures.is_empty()
        && trigger.object_filter.is_none();
    let hit = (source || attached) && trigger.object_filter == Some(TargetPredicate::Player);
    if trigger.event != TriggerEventKind::Damage || !(received || hit) {
        return None;
    }
    let observed_amount = program.parameters.len() == 2;
    // Any other arrangement goes on to the general admission rules.
    let direct = definition.kind == AbilityKind::Triggered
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
            == attached
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == SourceTapCondition::Any
        && trigger.activation_cost_filter == vizier_content_magic::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == vizier_content_magic::TriggerActivationKindFilter::Any
        && (trigger.condition_program.is_none() || (observed_amount && source))
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == vizier_content_magic::ZoneChangeReasonFilter::Any
        && !trigger.exclude_source
        && trigger.observation_condition.is_none()
        && invocations.actions.len() == 1
        && (!received || observed_amount)
        && (!attached || !observed_amount)
        && supports_program(program);
    direct.then_some(true)
}

/// One private choice. The affected player also chooses the cards and
/// the count comes from either the fixed instruction or the damage event.
fn supports_program(program: &Program) -> bool {
    let (player, count, operations) = match program.parameters.as_slice() {
        [player] => {
            let [Operation::ConstInt { out, value: 2 }, rest @ ..] = program.operations.as_slice()
            else {
                return false;
            };
            (player, out, rest)
        }
        [player, amount] => (player, amount, program.operations.as_slice()),
        [] | [_, _, _, ..] => return false,
    };
    program.kind == ProgramKind::TriggerResolution
        && player.value_type == ValueType::Player
        && count.value_type == ValueType::Int
        && program.captures.is_empty()
        && matches!(operations, [
            Operation::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser,
                inputs,
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ] if inputs.as_slice() == [*player, *player, *count])
}
