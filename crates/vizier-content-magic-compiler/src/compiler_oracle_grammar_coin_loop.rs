//! Bind repeating coin spells to their original players and stopping conditions.

use ir::{
    CoinOutcome, Condition, Expr, Instruction, KeywordAction, Operation, PlayerRef, PlayerSet,
    Recipients, TargetSlot,
};
use oracle_ir_grammar::model::ir;

use super::{Lowered, coin_flip, damage, single_announced_target, single_operation};
use crate::ability_spec::{one, spell_effects};
use crate::{BinaryBranchKind, EffectSpec, TargetSpecPredicate};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(PlayerRef::AbilityController))
        )
    {
        return None;
    }
    let (effect, syntax, mechanic) = match body.instructions.as_slice() {
        [Instruction::Repeatable(round)] if repeating_damage(round) => (
            EffectSpec::RepeatCoinFlipDamageUntilBothHeads,
            "spell.repeated_coin_flip_damage",
            "random.repeated_coin_flip_damage",
        ),
        [
            Instruction::Effect {
                operation:
                    Operation::Keyword {
                        actor: PlayerSet::One(PlayerRef::AbilityController),
                        action:
                            KeywordAction::SetStake {
                                amount: Expr::Constant(1),
                            },
                    },
                ..
            },
            Instruction::Repeatable(round),
        ] if repeating_stakes(round) => (
            EffectSpec::BinaryBranch {
                kind: BinaryBranchKind::RepeatingLifeStakes,
                success: Vec::new(),
                failure: Vec::new(),
            },
            "spell.repeating_coin_flip_life_stakes",
            "random.coin_flip_life_stakes",
        ),
        _ => return None,
    };
    Some((
        spell_effects(
            vec![one(TargetSpecPredicate::OpponentPlayer)],
            vec![effect],
            None,
        ),
        syntax,
        mechanic,
    ))
}

fn opponent(player: &PlayerRef) -> bool {
    matches!(
        player,
        PlayerRef::Target {
            slot: TargetSlot(0),
            index: 0
        }
    )
}

fn repeats(body: &ir::Program) -> bool {
    matches!(single_operation(body), Some(Operation::RepeatProcess))
}

fn repeating_damage(round: &ir::Program) -> bool {
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::Union(players),
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body: flip,
        },
        Instruction::Effect {
            operation: damage, ..
        },
        Instruction::If {
            condition: Condition::Not(stop),
            then,
            otherwise,
        },
    ] = round.instructions.as_slice()
    else {
        return false;
    };
    let [PlayerSet::One(first), PlayerSet::One(second)] = players.as_slice() else {
        return false;
    };
    if !matches!(first, PlayerRef::AbilityController) || !opponent(second) {
        return false;
    }
    if !matches!(single_operation(flip), Some(Operation::FlipCoin {
        player: PlayerRef::Bound(player), protocol: ir::CoinProtocol::Uncalled,
    }) if player.0 == binding.0)
    {
        return false;
    }
    let Some((
        Recipients::Players(PlayerSet::Matching {
            binding: subject,
            condition,
        }),
        Expr::Constant(1),
    )) = damage::from_source(damage)
    else {
        return false;
    };
    if !matches!(condition.as_ref(), Condition::CoinCameUp {
        player: Some(PlayerRef::Bound(player)), outcome: CoinOutcome::Tails,
    } if player.0 == subject.0)
    {
        return false;
    }
    let Condition::AllOf(conditions) = stop.as_ref() else {
        return false;
    };
    let [first, second] = conditions.as_slice() else {
        return false;
    };
    let heads_for_controller = |condition: &Condition| {
        matches!(
            condition,
            Condition::CoinCameUp {
                player: Some(PlayerRef::AbilityController),
                outcome: CoinOutcome::Heads,
            }
        )
    };
    let heads_for_opponent = |condition: &Condition| {
        matches!(condition, Condition::CoinCameUp {
        player: Some(player), outcome: CoinOutcome::Heads,
    } if opponent(player))
    };
    ((heads_for_controller(first) && heads_for_opponent(second))
        || (heads_for_opponent(first) && heads_for_controller(second)))
        && repeats(then)
        && otherwise.instructions.is_empty()
}

fn repeating_stakes(round: &ir::Program) -> bool {
    coin_flip::called_flip(round)
        .is_some_and(|(win, loss)| stake_branch(win, true) && stake_branch(loss, false))
}

fn stake_branch(branch: &ir::Program, won: bool) -> bool {
    let [
        Instruction::Effect {
            operation: controller,
            ..
        },
        Instruction::Effect {
            operation: target, ..
        },
        Instruction::Effect {
            operation:
                Operation::Keyword {
                    actor: PlayerSet::One(PlayerRef::AbilityController),
                    action: KeywordAction::DoubleStake,
                },
            ..
        },
        Instruction::Optional { decider, body },
    ] = branch.instructions.as_slice()
    else {
        return false;
    };
    if !repeats(body) {
        return false;
    }
    let (gain, loss) = if won {
        (controller, target)
    } else {
        (target, controller)
    };
    let (
        Operation::GainLife {
            players: PlayerSet::One(beneficiary),
            amount: Expr::Game(ir::GameValue::Stake),
        },
        Operation::LoseLife {
            players: PlayerSet::One(payer),
            amount: Expr::Game(ir::GameValue::Stake),
        },
    ) = (gain, loss)
    else {
        return false;
    };
    if won {
        matches!(beneficiary, PlayerRef::AbilityController)
            && opponent(payer)
            && matches!(decider, PlayerRef::AbilityController)
    } else {
        opponent(beneficiary) && matches!(payer, PlayerRef::AbilityController) && opponent(decider)
    }
}
