//! The counted source-reference form of the canonical token-copy proposal.
use super::{
    EvaluationError, ProgramEffect, Register, RegisterFile, TokenAttack, bool_value, int_value,
    object_set_value, object_value, player_set_value, player_value, token_definition_value,
};
use vizier_rules::ValueType;
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // The optional fifth and sixth inputs are how the tokens enter: tapped,
    // and attacking (a flag or the set of stated defenders).
    let [source, definition, player, count, entry @ ..] = inputs else {
        return Err(EvaluationError::UnsupportedProposal(
            vizier_rules::ProposalKind::CreateTokenCopy,
        ));
    };
    // Unlike the token count these are signed characteristics (107.1b).
    let size = match entry {
        [] | [_] | [_, _] => None,
        [_, _, power, toughness] => Some((
            int_value(registers, power.index)?,
            int_value(registers, toughness.index)?,
        )),
        _ => {
            return Err(EvaluationError::UnsupportedProposal(
                vizier_rules::ProposalKind::CreateTokenCopy,
            ));
        }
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
    // A set of sources is one proposal, so all its tokens enter in one
    // event. The work is linear in the members.
    let sources = if source.value_type == ValueType::ObjectSet {
        object_set_value(registers, source.index)?
    } else {
        std::slice::from_ref(object_value(registers, source.index)?)
    };
    let definition = token_definition_value(registers, definition.index)?;
    let controller = player_value(registers, player.index)?;
    let tapped = flag(0)?;
    let mut append = |attacking| {
        effects.extend(
            sources
                .iter()
                .map(|copied| ProgramEffect::CopyObjectTokens {
                    copied: copied.clone(),
                    size,
                    definition,
                    controller,
                    count,
                    tapped,
                    attacking,
                }),
        );
    };
    if let [_, players] = entry
        && players.value_type == ValueType::PlayerSet
    {
        // Keep the entire product in this proposal. Each replacement sees
        // the defender of its own copies, and the receipt spans them all.
        let players = player_set_value(registers, players.index)?;
        let actual = players
            .len()
            .saturating_mul(sources.len())
            .saturating_mul(usize::from(count).max(1));
        let maximum = vizier_rules::MAXIMUM_BOUNDED_ITEMS;
        if actual > usize::from(maximum) {
            return Err(EvaluationError::SelectionBoundExceeded { actual, maximum });
        }
        for player in players {
            append(TokenAttack::Stated(*player));
        }
    } else {
        append(if flag(1)? {
            TokenAttack::Chosen
        } else {
            TokenAttack::Not
        });
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
#[path = "evaluator_copy_tokens_tests.rs"]
pub mod tests;
