//! Collect each player's optional payment before damaging the nonpayers.

use oracle_ir_grammar::model::ir;

use super::super::{Lowered, casting, damage};
use ir::{Condition, CostPart, Expr, Instruction, ManaSymbol, Operation, PlayerRef, PlayerSet};

pub(super) fn lower(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players: PlayerSet::One(PlayerRef::AbilityController),
    } = event
    else {
        return None;
    };
    let [
        Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body: payments,
        },
        Instruction::Effect {
            operation: payoff, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: PlayerRef::Bound(payer),
                    optional: true,
                    cost,
                },
            result: receipt,
        },
    ] = payments.instructions.as_slice()
    else {
        return None;
    };
    if payer.0 != binding.0 {
        return None;
    }
    let [CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [colored, generic] = alternatives.as_slice() else {
        return None;
    };
    if !matches!(colored.parts.as_slice(), [CostPart::Mana(mana)]
        if matches!(mana.as_slice(), [ManaSymbol::Color(_)]))
        || !matches!(generic.parts.as_slice(), [CostPart::Mana(mana)]
            if matches!(mana.as_slice(), [ManaSymbol::Generic(amount)] if *amount > 0))
    {
        return None;
    }
    let (ir::Recipients::Players(PlayerSet::Intersection(recipients)), Expr::Constant(amount)) =
        damage::from_source(payoff)?
    else {
        return None;
    };
    let [PlayerSet::All, PlayerSet::Matching { binding, condition }] = recipients.as_slice() else {
        return None;
    };
    let Condition::Not(chosen) = condition.as_ref() else {
        return None;
    };
    if *amount <= 0
        || !matches!(chosen.as_ref(), Condition::PlayerPaymentChosen {
            player: PlayerRef::Bound(recipient), result,
        } if recipient.0 == binding.0 && result.0 == receipt.0)
    {
        return None;
    }
    Some(
        crate::compiler_triggers::each_player_upkeep_damage_unless_paid(
            *amount,
            casting::parsed_mana_cost(colored)?,
            casting::parsed_mana_cost(generic)?,
        ),
    )
}
