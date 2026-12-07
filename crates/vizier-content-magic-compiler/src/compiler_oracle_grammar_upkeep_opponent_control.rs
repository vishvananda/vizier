//! Mandatory upkeep sacrifice followed by one opponent's optional control choice.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::{Lowered, payment};

pub(super) fn lower(event: &ir::EventSpec, body: &ir::Program) -> Option<Lowered> {
    use ir::PlayerRef::AbilityController;
    use ir::{Condition, Instruction, ObjectRef::Source, ObjectSet, Operation};

    let ir::EventSpec::Turn {
        point: ir::TurnPoint::UpkeepBegins,
        players: ir::PlayerSet::One(AbilityController),
    } = event
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: AbilityController,
                    cost,
                    optional: false,
                },
            result,
        },
        Instruction::If {
            condition: Condition::Not(unpaid),
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty()
        || !matches!(unpaid.as_ref(), Condition::PaymentChosen(receipt) if receipt.0 == result.0)
    {
        return None;
    }
    let (count, subtype) = payment::basic_land_sacrifice(cost)?;
    let [
        Instruction::Effect {
            operation:
                Operation::SetTapped {
                    objects: ObjectSet::One(Source),
                    tapped: true,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::PlayersDo {
                    players: ir::PlayerSet::OpponentsOf(AbilityController),
                    any_one: true,
                    optional: true,
                    once_each_turn: false,
                    body: opponent,
                    otherwise,
                },
            ..
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    let [ir::Operand::Program(opponent)] = opponent.as_slice() else {
        return None;
    };
    if !otherwise.is_empty() || !control_sequence(&opponent.instructions) {
        return None;
    }
    Some(crate::compiler_upkeep::upkeep_sacrifice_or_opponent_control(count, subtype))
}

fn control_sequence(instructions: &[ir::Instruction]) -> bool {
    use ir::PlayerRef::{AbilityController, Acting};
    use ir::{Instruction, ObjectFilter, ObjectRef::Source, ObjectSet, Operation};

    let [
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: Acting,
                    objects:
                        ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            filter: ObjectFilter::AllOf(filters),
                        },
                    count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
                    constraints,
                },
            result,
        },
        Instruction::Effect {
            operation:
                Operation::CreateContinuousEffect {
                    source: Source,
                    affected: ir::EffectSubjects::Objects(ObjectSet::Selected(selected)),
                    changes,
                    duration: ir::Duration::WhileOnBattlefield(Source),
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = instructions
    else {
        return false;
    };
    let exact_creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    let exact_controller = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ControlledBy(ir::PlayerSet::One(AbilityController))
        )
    };
    let [first, second] = filters.as_slice() else {
        return false;
    };
    constraints.is_empty()
        && ((exact_creature(first) && exact_controller(second))
            || (exact_creature(second) && exact_controller(first)))
        && selected.0 == result.0
        && matches!(changes.as_slice(), [ir::Change::SetController(Acting)])
}
