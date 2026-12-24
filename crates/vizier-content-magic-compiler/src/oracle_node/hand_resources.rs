//! Coordinated resource changes (rules 101.4, 608.2c and 608.2e).
//! Each phase visits every player with a fresh loop binding. Counts read
//! that player's state at that phase, or a named receipt from an earlier one.
use super::super::vocabulary::permanent_type;
use super::Visit;
use crate::PermanentType;
use ir::{Expr, Instruction, ObjectFilter as Filter, ObjectSet, Operation, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Program, ResourceSequenceKind as Sequence};

fn phase(step: &Instruction) -> Option<(Visit, &Operation, u32)> {
    let (visit @ Visit::All(_), [Instruction::Effect { operation, result }]) = Visit::body(step)?
    else {
        return None;
    };
    Some((visit, operation, result.0))
}

impl Visit {
    fn controls(self, objects: &ObjectSet, kind: PermanentType) -> bool {
        let Some(Filter::AllOf(parts)) = objects.battlefield_filter() else {
            return false;
        };
        let ([Filter::CardType(card), Filter::ControlledBy(controller)]
        | [Filter::ControlledBy(controller), Filter::CardType(card)]) = parts.as_slice()
        else {
            return false;
        };
        permanent_type(card) == Some(kind) && self.recipient(controller)
    }
}

fn minimum(expr: &Expr) -> Option<&ir::PlayerNumber> {
    let Expr::AmongPlayers {
        players: PlayerSet::All,
        aggregation: ir::Aggregation::Minimum,
        number,
    } = expr
    else {
        return None;
    };
    Some(number)
}

fn equalize_permanents(step: &Instruction, kind: PermanentType) -> Option<()> {
    let (
        visit,
        Operation::SacrificeAllBut {
            players,
            objects,
            keep,
        },
        _,
    ) = phase(step)?
    else {
        return None;
    };
    let ir::PlayerNumber::Permanents(counted) = minimum(keep)? else {
        return None;
    };
    (visit.recipient(players)
        && matches!(counted.as_ref(), Filter::CardType(card) if permanent_type(card) == Some(kind))
        && matches!(objects.battlefield_filter(), Some(Filter::CardType(card)) if permanent_type(card) == Some(kind)))
    .then_some(())
}

fn equalize(lands: &Instruction, hand: &Instruction, creatures: &Instruction) -> Option<Program> {
    equalize_permanents(lands, PermanentType::Land)?;
    let (visit, Operation::DiscardAllBut { players, keep }, _) = phase(hand)? else {
        return None;
    };
    if !visit.recipient(players) || !matches!(minimum(keep), Some(ir::PlayerNumber::CardsInHand)) {
        return None;
    }
    equalize_permanents(creatures, PermanentType::Creature)?;
    Some(crate::compiler_equalization::program())
}

fn fraction(amount: &Expr) -> Option<(&Expr, u16)> {
    let Expr::Divide {
        numerator,
        denominator,
        rounding: ir::Rounding::Up,
    } = amount
    else {
        return None;
    };
    let Expr::Constant(n @ 2..=4) = denominator.as_ref() else {
        return None;
    };
    Some((numerator, u16::try_from(*n).ok()?))
}

fn sacrifice(step: &Instruction, kind: PermanentType, divisor: u16) -> Option<()> {
    let (
        visit,
        Operation::Sacrifice {
            players,
            objects,
            choose: Some(ir::Count::AsManyAsCan(amount)),
        },
        _,
    ) = phase(step)?
    else {
        return None;
    };
    let (Expr::CountObjects(counted), part) = fraction(amount)? else {
        return None;
    };
    (part == divisor
        && visit.recipient(players)
        && visit.controls(counted, kind)
        && matches!(objects.battlefield_filter(), Some(Filter::CardType(card)) if permanent_type(card) == Some(kind)))
    .then_some(())
}

fn loss(
    life: &Instruction,
    hand: &Instruction,
    creatures: &Instruction,
    lands: &Instruction,
) -> Option<Sequence> {
    let (visit, Operation::LoseLife { players, amount }, _) = phase(life)? else {
        return None;
    };
    let (
        Expr::PlayerNumber {
            player,
            number: ir::PlayerNumber::Life,
        },
        divisor,
    ) = fraction(amount)?
    else {
        return None;
    };
    if !visit.recipient(players) || !visit.binds(player) {
        return None;
    }
    let (
        visit,
        Operation::Discard {
            players,
            amount,
            random: false,
        },
        _,
    ) = phase(hand)?
    else {
        return None;
    };
    let (Expr::CountObjects(cards), part) = fraction(amount)? else {
        return None;
    };
    if part != divisor
        || !visit.recipient(players)
        || !matches!(visit.zone(cards), Some(ir::EventZone::Hand))
    {
        return None;
    }
    sacrifice(creatures, PermanentType::Creature, divisor)?;
    sacrifice(lands, PermanentType::Land, divisor)?;
    Some(Sequence::FractionalLoss { divisor })
}

fn discard_damage(discard: &Instruction, damage: &Instruction) -> Option<Sequence> {
    let (
        visit @ Visit::All(_),
        [
            Instruction::Effect {
                result: choice,
                operation:
                    Operation::ChooseObjects {
                        player,
                        objects,
                        count: ir::Count::UpTo(Expr::Constant(3)),
                        constraints,
                    },
            },
            Instruction::Effect {
                result: receipt,
                operation:
                    Operation::DiscardObjects {
                        objects: ObjectSet::Selected(selected),
                    },
            },
        ],
    ) = Visit::body(discard)?
    else {
        return None;
    };
    if !visit.binds(player)
        || !matches!(visit.zone(objects), Some(ir::EventZone::Hand))
        || !constraints.is_empty()
        || choice.0 != selected.0
        || choice.0 == u32::MAX
        || receipt.0 == u32::MAX
        || receipt.0 == choice.0
    {
        return None;
    }
    let (
        visit,
        Operation::DealDamage {
            source: ir::ObjectRef::Source,
            recipients: ir::Recipients::Players(players),
            amount: Expr::Subtract(limit, moved),
            preventable: true,
            additional,
            rider: None,
        },
        _,
    ) = phase(damage)?
    else {
        return None;
    };
    let (Expr::Constant(3), Expr::CountObjects(objects)) = (limit.as_ref(), moved.as_ref()) else {
        return None;
    };
    let ObjectSet::MovedBy {
        result,
        player,
        phase: ir::ObjectPhase::After,
    } = objects.as_ref()
    else {
        return None;
    };
    (additional.is_empty()
        && visit.recipient(players)
        && visit.binds(player)
        && result.0 == receipt.0)
        .then_some(Sequence::OptionalDiscardThenDamage { maximum: 3 })
}

fn ante(visit: Visit, op: &Operation) -> Option<()> {
    let Operation::Move {
        objects:
            ObjectSet::Take {
                objects,
                count: Expr::Constant(1),
                from: ir::SequenceEnd::Top,
            },
        destination: ir::MovementDestination::Ante(arrival),
        qualifiers,
    } = op
    else {
        return None;
    };
    (matches!(visit.zone(objects), Some(ir::EventZone::Library))
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && qualifiers.is_empty())
    .then_some(())
}

fn pay_for_life(offer: &Instruction, settlement: &Instruction) -> Option<Sequence> {
    let (
        visit,
        Operation::PayCost {
            player,
            cost,
            optional: true,
        },
        receipt,
    ) = phase(offer)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: actor,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    if receipt == u32::MAX || !visit.binds(player) || !visit.binds(actor) {
        return None;
    }
    ante(visit, operation)?;
    let Instruction::ForEachPlayer {
        players:
            PlayerSet::Matching {
                binding: predicate,
                condition,
            },
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = settlement
    else {
        return None;
    };
    let ir::Condition::PlayerPaymentChosen {
        player: PlayerRef::Bound(payer),
        result,
    } = condition.as_ref()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::SetLifeTotal {
                    players,
                    amount: Expr::Constant(total),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (predicate.0 == payer.0 && result.0 == receipt && Visit::All(binding.0).recipient(players))
        .then_some(Sequence::OptionalTopCardAnte {
            life_total: u16::try_from(*total).ok()?,
        })
}

pub(super) fn program(steps: &[Instruction]) -> Option<Program> {
    let sequence = match steps {
        [one] => {
            let (visit, op, _) = phase(one)?;
            ante(visit, op)?;
            return Some(crate::compiler_ante::required_each_player_top_card_program());
        }
        [one, two] => discard_damage(one, two).or_else(|| pay_for_life(one, two))?,
        [lands, hand, creatures] => return equalize(lands, hand, creatures),
        [life, hand, creatures, lands] => loss(life, hand, creatures, lands)?,
        _ => return None,
    };
    Some(crate::compiler_discard::lower_each_player_resource_sequence(sequence))
}
