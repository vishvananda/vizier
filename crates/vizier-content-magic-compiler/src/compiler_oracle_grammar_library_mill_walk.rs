use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{activated_effects, one, ordinary_activation};
use crate::{EffectSpec, ManaCostExpr, ManaSymbol, TargetSpecPredicate};

use super::super::{
    Lowered, activation_costs::base_activation_limits, activation_targets::player_target,
    single_announced_target,
};
use ir::{Expr, Instruction, ObjectFilter, ObjectRef, ObjectSet, Operation, PlayerRef, PlayerSet};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol] = cost.parts.as_slice() else {
        return None;
    };
    if !matches!(symbols.as_slice(), [ir::ManaSymbol::X])
        || !base_activation_limits(limits, false)
        || !matches!(
            limits.modifiers.as_slice(),
            [ir::Change::ActivationRule(ir::ActivationRule::XNotZero)]
        )
    {
        return None;
    }
    let target = single_announced_target(announcement)?;
    if player_target(target) != Some(TargetSpecPredicate::OpponentPlayer) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::MillUntil {
                    actor:
                        PlayerSet::One(PlayerRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                    cards: ObjectFilter::CardType(CardType::Creature),
                    at_most: Expr::AnnouncedX,
                },
            result,
        },
        Instruction::If {
            condition:
                ir::Condition::Compare {
                    left: Expr::CountObjects(matching),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::GreaterOrEqual,
                            value: Expr::Constant(1),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !creature_arrivals(matching, result)
        || !reanimates_arrival(then, result)
    {
        return None;
    }
    Some((
        activated_effects(
            ordinary_activation(
                ManaCostExpr {
                    symbols: vec![ManaSymbol::Variable],
                },
                true,
            ),
            vec![one(TargetSpecPredicate::OpponentPlayer)],
            vec![EffectSpec::MillUntilAndReanimate],
            None,
        ),
        "activated.mill_until_and_reanimate",
        "zone.mill_until_and_reanimate",
    ))
}

fn creature_arrivals(objects: &ObjectSet, expected: &ir::ResultId) -> bool {
    matches!(objects, ObjectSet::Matching {
        objects,
        filter: ObjectFilter::CardType(CardType::Creature),
    } if matches!(objects.as_ref(), ObjectSet::Transition {
        phase: ir::ObjectPhase::After, result,
    } if result.0 == expected.0))
}

fn reanimates_arrival(program: &ir::Program, milled: &ir::ResultId) -> bool {
    let [
        Instruction::Effect {
            operation:
                Operation::Sacrifice {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    objects: ObjectSet::One(ObjectRef::Source),
                    choose: None,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: PlayerRef::AbilityController,
                    objects,
                    count: ir::Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
            result: chosen,
        },
        Instruction::Effect {
            operation:
                Operation::Move {
                    objects: ObjectSet::Selected(selected),
                    destination:
                        ir::MovementDestination::Battlefield {
                            controller: ir::EntryController::Player(PlayerRef::AbilityController),
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    creature_arrivals(objects, milled)
        && constraints.is_empty()
        && chosen.0 == selected.0
        && !arrival.tapped
        && arrival.controller.is_none()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty()
}
