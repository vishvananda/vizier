use vizier_rules::{ActionKind, CapturedRuleKind, DurationKind, Operation, ProgramKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_cant_attack_this_turn(
    decoder: &ProgramDecoder<'_>,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    let [controller] = decoder.program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cant-attack controller parameter",
        ));
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: CapturedRuleKind::CantAttack,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cant-attack resolution program",
        ));
    };
    if decoder.program.kind != ProgramKind::Resolution
        || !decoder.program.captures.is_empty()
        || controller.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || rule.value_type != ValueType::CapturedRule
        || input != controller
        || inputs.as_slice() != [*rule, *target, *duration]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "cant-attack typed operands",
        ));
    }
    output.token(RulesTextToken::Text(
        "Creatures can't attack this turn.".to_owned(),
    ));
    Ok(())
}
