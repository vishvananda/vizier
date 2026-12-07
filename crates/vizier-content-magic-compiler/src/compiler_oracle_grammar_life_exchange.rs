//! Bind Oracle life exchanges to their announced players.

use oracle_ir_grammar::model::ir::{
    self, Condition, Expr, Instruction, Operation, PlayerPairAction, PlayerRef, PlayerSet,
};

use crate::ability_spec::{one, spell_effects};
use crate::{AbilityAst, EffectPrimitive, EffectSpec, TargetSpec, TargetSpecPredicate};

use super::{Lowered, activation, activation_targets, single_announced_target, single_operation};

pub(super) fn spell(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let predicate = predicate(announcement)?;
    let effect = exchange(then, false, Some(maximum_difference(condition)?))?;
    Some((
        spell_effects(vec![one(predicate)], vec![effect], None),
        "spell.exchange_life_with_target",
        "life.exchange_with_target",
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let (target, effect) = match single_announced_target(announcement) {
        Some(_) => (one(predicate(announcement)?), exchange(body, false, None)?),
        None => (two_players(announcement)?, exchange(body, true, None)?),
    };
    let (activation, additional) = activation::fixed_cost(cost, limits)?;
    Some((
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: vec![target],
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
        "activated.exchange_life_with_target",
        "life.exchange_with_target",
    ))
}

fn predicate(announcement: &ir::Announcement) -> Option<TargetSpecPredicate> {
    let predicate = activation_targets::player_target(single_announced_target(announcement)?)?;
    matches!(
        predicate,
        TargetSpecPredicate::Player | TargetSpecPredicate::OpponentPlayer
    )
    .then_some(predicate)
}

fn first_player(player: &PlayerRef) -> bool {
    matches!(
        player,
        PlayerRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        }
    )
}

fn two_players(announcement: &ir::Announcement) -> Option<TargetSpec> {
    let target = super::lone_target_slot(announcement)?;
    if !matches!(target.count, ir::Count::Exactly(Expr::Constant(2)))
        || !super::spell_program::plain_player(target)
    {
        return None;
    }
    Some(TargetSpec {
        minimum: 2,
        maximum: 2,
        ..one(TargetSpecPredicate::Player)
    })
}

fn exchange(
    body: &ir::Program,
    two_targets: bool,
    maximum_difference: Option<u64>,
) -> Option<EffectSpec> {
    let Operation::TowardPlayer {
        action: PlayerPairAction::ExchangeLife,
        actor: PlayerSet::One(first),
        player: second,
    } = single_operation(body)?
    else {
        return None;
    };
    let valid = if two_targets {
        first_player(first)
            && matches!(
                second,
                PlayerRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 1
                }
            )
    } else {
        matches!(first, PlayerRef::AbilityController) && first_player(second)
    };
    valid.then_some(EffectSpec::Primitive(EffectPrimitive::ExchangeLifeTotals {
        two_targets,
        maximum_difference,
    }))
}

fn maximum_difference(condition: &Condition) -> Option<u64> {
    let Condition::Compare {
        left: Expr::Difference(first, second),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: Expr::Constant(bound),
            },
    } = condition
    else {
        return None;
    };
    let controller = |expression: &Expr| {
        matches!(
            expression,
            Expr::PlayerNumber {
                player: PlayerRef::AbilityController,
                number: ir::PlayerNumber::Life
            }
        )
    };
    let target = |expression: &Expr| matches!(expression, Expr::PlayerNumber { player, number: ir::PlayerNumber::Life } if first_player(player));
    if !(controller(first) && target(second) || target(first) && controller(second)) {
        return None;
    }
    u64::try_from(*bound).ok()
}
