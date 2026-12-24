//! The counted source-reference form of the canonical token-copy proposal.
use super::{
    EvaluationError, ProgramEffect, Register, RegisterFile, bool_value, int_value, object_value,
    player_value, token_definition_value,
};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // The optional fifth and sixth inputs are how the tokens enter: tapped,
    // and attacking.
    let [source, definition, player, count, entry @ ..] = inputs else {
        return Err(EvaluationError::UnsupportedProposal(
            vizier_rules::ProposalKind::CreateTokenCopy,
        ));
    };
    let flag = |index: usize| {
        entry
            .get(index)
            .map(|value| bool_value(registers, value.index))
            .transpose()
            .map(|value| value.unwrap_or(false))
    };
    let amount = int_value(registers, count.index)?;
    let count = u16::try_from(amount)
        .ok()
        .filter(|n| *n <= vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .ok_or(EvaluationError::InvalidTokenCount(amount))?;
    effects.push(ProgramEffect::CopyObjectTokens {
        copied: object_value(registers, source.index)?.clone(),
        definition: token_definition_value(registers, definition.index)?,
        controller: player_value(registers, player.index)?,
        count,
        tapped: flag(0)?,
        attacking: flag(1)?,
    });
    Ok(())
}
#[cfg(test)]
#[path = "evaluator_copy_tokens_tests.rs"]
pub(super) mod tests;
