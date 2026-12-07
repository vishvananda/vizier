//! Render the exact player-wide EOT Flash permission followed by one draw.

use super::ProgramDecoder;
use crate::{AbilityDefinition, AbilityKind};
use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProposalKind, ValueType,
};

use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("spell-wide EOT Flash and draw");
    let [player] = decoder.program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ConstCapturedRule {
            out: rule,
            value: CapturedRuleKind::CastSpellsAsThoughFlash,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateRuleEffect,
            inputs: rule_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstInt {
            out: count,
            value: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw_inputs,
        },
        Operation::Return,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell
        || decoder.program.kind != vizier_rules::ProgramKind::Resolution
        || !decoder.program.captures.is_empty()
        || player.value_type != ValueType::Player
        || target.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || rule.value_type != ValueType::CapturedRule
        || count.value_type != ValueType::Int
        || input != player
        || rule_inputs.as_slice() != [*rule, *target, *duration]
        || draw_inputs.as_slice() != [*player, *count]
    {
        return Err(invalid());
    }
    let mut output = super::super::fragments::TokenBuilder::default();
    output.text("You may cast spells this turn as though they had flash.\nDraw a card.");
    Ok(output.finish())
}
