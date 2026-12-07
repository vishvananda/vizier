//! Bind the resolved subgame result to the specified players' fractional life loss.

use oracle_ir_grammar::model::ir::{
    self, Condition, Expr, Instruction, KeywordAction, Operation, PlayerNumber, PlayerRef,
    PlayerSet,
};

use super::super::{Lowered, single_operation, unannounced};

pub(super) fn library_subgame_life_loss(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            result: played,
            operation:
                Operation::Keyword {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    action: KeywordAction::PlaySubgame,
                },
        },
        Instruction::ForEachPlayer {
            players:
                PlayerSet::Matching {
                    binding: matched,
                    condition,
                },
            binding: affected,
            starting_with: None,
            in_chosen_direction: false,
            body: loss,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (condition, result_players) = match condition.as_ref() {
        Condition::Not(inner) => (inner.as_ref(), crate::SubgameResultPlayers::Nonwinners),
        condition => (condition, crate::SubgameResultPlayers::Winners),
    };
    if !matches!(condition, Condition::WonSubgame { player: PlayerRef::Bound(participant), result }
        if participant.0 == matched.0 && result.0 == played.0)
    {
        return None;
    }
    let Operation::LoseLife {
        players: PlayerSet::One(PlayerRef::Bound(recipient)),
        amount:
            Expr::Divide {
                numerator,
                denominator,
                rounding,
            },
    } = single_operation(loss)?
    else {
        return None;
    };
    if recipient.0 != affected.0
        || !matches!(numerator.as_ref(), Expr::PlayerNumber { player: PlayerRef::Bound(owner), number: PlayerNumber::Life }
            if owner.0 == affected.0)
    {
        return None;
    }
    let Expr::Constant(divisor @ (2 | 3)) = denominator.as_ref() else {
        return None;
    };
    let rounding = super::super::object_count::lower_rounding(rounding);
    Some(crate::compiler_subgame::library_subgame_life_loss(
        result_players,
        (*divisor).try_into().ok()?,
        rounding,
    ))
}
