//! Exact typed contract shared by admission and rules-text decoding.
use vizier_rules::{
    ActionKind, DurationKind, DurationPlayer, DurationStep, Operation, ProgramKind, ValueType,
};

pub(crate) fn valid(program: &vizier_rules::Program) -> bool {
    let [player, kind, source] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: 1,
        },
        Operation::ConstInt {
            out: validation,
            value: vizier_rules::RESOURCE_VALIDATION_NONE,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddValidatedResource,
            inputs: mana_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstDuration {
            out: duration,
            value:
                DurationKind::UntilNextStep {
                    player: DurationPlayer::EffectController,
                    step: DurationStep::Upkeep,
                },
        },
        Operation::ApplyAction {
            kind: ActionKind::RestrictObjectUntap,
            inputs: restriction_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || kind.value_type != ValueType::Int
        || source.value_type != ValueType::Target
        || amount.value_type != ValueType::Int
        || validation.value_type != ValueType::Int
        || duration.value_type != ValueType::Duration
        || mana_inputs.as_slice() != [*player, *kind, *amount, *validation]
        || restriction_inputs.as_slice() != [*source, *duration]
    {
        return false;
    }
    true
}

#[cfg(test)]
#[path = "mana_next_untap_tests.rs"]
pub(crate) mod tests;
