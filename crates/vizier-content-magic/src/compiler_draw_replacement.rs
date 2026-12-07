use vizier_rules::ObjectRelationKind;
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, Operation, Program,
    ProgramKind, ProposalKind, SelectorKind, ValueType,
};

pub const DRAW_REPLACEMENT_COUNT_CAPTURE: u16 = 0;
pub const UNTAP_STEP_RESTRICTION_TARGET_CAPTURE: u16 = 0;
pub const COUNTER_UNTAP_RESTRICTION_COUNTER_CAPTURE: u16 = 1;
pub const DESTRUCTION_REPLACEMENT_TARGET_CAPTURE: u16 = 0;
pub const TARGET_DAMAGE_REDIRECTION_CAPTURE: u16 = 1;
pub const CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE: u16 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatedReplacement {
    OutsideGameCardDraw,
    LibrarySelectionDraw {
        count_capture: u16,
    },
    UntapDuringControllersUntapStep {
        target_capture: u16,
    },
    UntapDuringControllersUntapStepWhileCounter {
        target_capture: u16,
        counter_capture: u16,
    },
    DestructionRemoveDamage {
        target_capture: u16,
    },
    TargetDamageToSource {
        target_capture: u16,
    },
    UnblockedCombatDamageToSource,
    CreatureDamageToController,
}

#[must_use]
pub fn decode_created_replacement(program: &Program) -> Option<CreatedReplacement> {
    decode_outside_game_card_draw(program)
        .or_else(|| decode_library_selection_draw(program))
        .or_else(|| {
            crate::combat_counter_untap_program::counter_kind(program).map(|_| {
                CreatedReplacement::UntapDuringControllersUntapStepWhileCounter {
                    target_capture: 0,
                    counter_capture: COUNTER_UNTAP_RESTRICTION_COUNTER_CAPTURE,
                }
            })
        })
        .or_else(|| decode_counter_untap_restriction(program))
        .or_else(|| decode_untap_step_restriction(program))
        .or_else(|| decode_destruction_remove_damage(program))
        .or_else(|| decode_target_damage_to_source(program))
        .or_else(|| decode_creature_damage_to_controller(program))
        .or_else(|| decode_unblocked_combat_damage_to_source(program))
}

#[must_use]
pub fn is_chosen_source_damage_redirection_to_target(program: &Program) -> bool {
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateChosenSourceDamageRedirection,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }]
        && target.value_type == ValueType::Target
        && validated == target
        && *capture_tag == CHOSEN_SOURCE_DAMAGE_REDIRECTION_TARGET_CAPTURE
        && captured == target
        && inputs.as_slice() == [*target]
}

#[must_use]
pub fn is_chosen_source_damage_prevention_to_target(program: &Program) -> bool {
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::PreventChosenSourceDamageToTarget,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && validated == target
        && inputs.as_slice() == [*target]
}

fn decode_target_damage_to_source(program: &Program) -> Option<CreatedReplacement> {
    let [target, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: TARGET_DAMAGE_REDIRECTION_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }]
        && target.value_type == ValueType::Target
        && ability.value_type == ValueType::Ability
        && validated == target
        && *capture_tag == TARGET_DAMAGE_REDIRECTION_CAPTURE
        && captured == target
        && duration.value_type == ValueType::Duration
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::TargetDamageToSource {
        target_capture: TARGET_DAMAGE_REDIRECTION_CAPTURE,
    })
}

fn decode_creature_damage_to_controller(program: &Program) -> Option<CreatedReplacement> {
    let [player, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: marker,
            value: 18,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && marker.value_type == ValueType::Int
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::CreatureDamageToController)
}

fn decode_unblocked_combat_damage_to_source(program: &Program) -> Option<CreatedReplacement> {
    let [ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::UnblockedCombatDamageToSource)
}

#[must_use]
pub fn is_outside_game_card_draw_replacement(program: &Program) -> bool {
    matches!(
        decode_created_replacement(program),
        Some(CreatedReplacement::OutsideGameCardDraw)
    )
}

fn decode_outside_game_card_draw(program: &Program) -> Option<CreatedReplacement> {
    let [player, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures.is_empty()
        && player.value_type == ValueType::Player
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::OutsideGameCardDraw)
}

#[must_use]
pub fn is_library_selection_draw_replacement(program: &Program) -> bool {
    matches!(
        decode_created_replacement(program),
        Some(CreatedReplacement::LibrarySelectionDraw { .. })
    )
}

fn decode_library_selection_draw(program: &Program) -> Option<CreatedReplacement> {
    let [player, ability, count] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::Capture {
            capture_tag: count_capture,
            value: captured_count,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: DRAW_REPLACEMENT_COUNT_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            }]
        && player.value_type == ValueType::Player
        && ability.value_type == ValueType::Ability
        && count.value_type == ValueType::Int
        && duration.value_type == ValueType::Duration
        && *count_capture == DRAW_REPLACEMENT_COUNT_CAPTURE
        && captured_count == count
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::LibrarySelectionDraw {
        count_capture: DRAW_REPLACEMENT_COUNT_CAPTURE,
    })
}

fn decode_counter_untap_restriction(program: &Program) -> Option<CreatedReplacement> {
    let [source, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: relation,
            value: relation_value,
        },
        Operation::Select {
            out: objects,
            selector: SelectorKind::RelatedObjectsOfObject,
            inputs: selection_inputs,
            maximum,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: iteration_maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::AsTarget {
            out: target,
            input: target_object,
        },
        Operation::ConstInt {
            out: counter,
            value: counter_value,
        },
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: counter_inputs,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag: target_capture,
            value: captured_target,
        },
        Operation::ConstDuration {
            out: continuous_duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: continuous_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag: counter_capture,
            value: captured_counter,
        },
        Operation::ConstDuration {
            out: replacement_duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs: replacement_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures
            == [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                },
                CaptureSpec {
                    tag: COUNTER_UNTAP_RESTRICTION_COUNTER_CAPTURE,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ]
        && source.value_type == ValueType::Object
        && ability.value_type == ValueType::Ability
        && relation.value_type == ValueType::Int
        && *relation_value == ObjectRelationKind::CombatOpponent.runtime_tag()
        && selection_inputs.as_slice() == [*source, *relation]
        && *maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && *collection == *objects
        && item.value_type == ValueType::Object
        && *iteration_maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && target_object == item
        && target.value_type == ValueType::Target
        && counter.value_type == ValueType::Int
        && crate::CounterKind::from_runtime_tag(*counter_value).is_some()
        && counter_inputs.as_slice() == [*target, *counter, *amount]
        && tapped.value_type == ValueType::Bool
        && tap_inputs.as_slice() == [*target, *tapped]
        && *target_capture == 0
        && captured_target == target
        && continuous_duration.value_type == ValueType::Duration
        && continuous_inputs.as_slice() == [*ability, *continuous_duration]
        && *counter_capture == COUNTER_UNTAP_RESTRICTION_COUNTER_CAPTURE
        && captured_counter == counter
        && replacement_duration.value_type == ValueType::Duration
        && replacement_inputs.as_slice() == [*ability, *replacement_duration])
    .then_some(
        CreatedReplacement::UntapDuringControllersUntapStepWhileCounter {
            target_capture: 0,
            counter_capture: COUNTER_UNTAP_RESTRICTION_COUNTER_CAPTURE,
        },
    )
}

fn decode_untap_step_restriction(program: &Program) -> Option<CreatedReplacement> {
    decode_untap_source_next_step_restriction(program)
        .or_else(|| decode_untap_next_step_restriction(program))
        .or_else(|| decode_untap_while_source_tapped(program))
}

fn decode_untap_source_next_step_restriction(program: &Program) -> Option<CreatedReplacement> {
    let [source, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::AsTarget {
            out: source_target,
            input: source_input,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: shroud_duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: continuous_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstDuration {
            out: duration,
            value:
                DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        && source.value_type == ValueType::Object
        && ability.value_type == ValueType::Ability
        && source_target.value_type == ValueType::Target
        && tapped.value_type == ValueType::Bool
        && shroud_duration.value_type == ValueType::Duration
        && duration.value_type == ValueType::Duration
        && captured == source
        && source_input == source
        && *capture_tag == UNTAP_STEP_RESTRICTION_TARGET_CAPTURE
        && tap_inputs.as_slice() == [*source_target, *tapped]
        && continuous_inputs.as_slice() == [*ability, *shroud_duration]
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::UntapDuringControllersUntapStep {
        target_capture: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
    })
}

fn decode_untap_next_step_restriction(program: &Program) -> Option<CreatedReplacement> {
    let [target, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value:
                DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }]
        && target.value_type == ValueType::Target
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && validated == target
        && captured == target
        && *capture_tag == UNTAP_STEP_RESTRICTION_TARGET_CAPTURE
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::UntapDuringControllersUntapStep {
        target_capture: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
    })
}

fn decode_untap_while_source_tapped(program: &Program) -> Option<CreatedReplacement> {
    let [target, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::WhileSourceRemainsTapped,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs: replacement_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }]
        && target.value_type == ValueType::Target
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && validated == target
        && captured == target
        && *capture_tag == UNTAP_STEP_RESTRICTION_TARGET_CAPTURE
        && tap_inputs.as_slice() == [*target, *tapped]
        && replacement_inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::UntapDuringControllersUntapStep {
        target_capture: UNTAP_STEP_RESTRICTION_TARGET_CAPTURE,
    })
}

fn decode_destruction_remove_damage(program: &Program) -> Option<CreatedReplacement> {
    let [target, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateReplacementEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Resolution
        && program.captures
            == [CaptureSpec {
                tag: DESTRUCTION_REPLACEMENT_TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            }]
        && target.value_type == ValueType::Target
        && ability.value_type == ValueType::Ability
        && duration.value_type == ValueType::Duration
        && validated == target
        && captured == target
        && *capture_tag == DESTRUCTION_REPLACEMENT_TARGET_CAPTURE
        && inputs.as_slice() == [*ability, *duration])
    .then_some(CreatedReplacement::DestructionRemoveDamage {
        target_capture: DESTRUCTION_REPLACEMENT_TARGET_CAPTURE,
    })
}
