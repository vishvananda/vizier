//! Recognize the source spell's Bargain payment and its entry consequences.
use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate,
    ZoneMoveDestination, ZoneMovePlacement,
};

use super::{
    first_target, single_operation, single_target, target_domain, target_move, unannounced,
};

pub(super) fn is_bargained_source(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Bargained),
        }
    )
}

pub(super) fn entry(announcement: &ir::Announcement, body: &ir::Program) -> Option<AbilityAst> {
    if unannounced(announcement) {
        return entry_life(body);
    }
    entry_exile(single_target(announcement)?, single_operation(body)?)
}

fn entry_life(body: &ir::Program) -> Option<AbilityAst> {
    use ir::{Expr::Constant, Instruction, Operation, PlayerRef::AbilityController, PlayerSet};
    let [
        Instruction::Effect {
            operation: loss, ..
        },
        Instruction::Effect {
            operation: gain, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let (
        Operation::LoseLife {
            amount: Constant(loss),
            players: PlayerSet::OpponentsOf(AbilityController),
        },
        Operation::GainLife {
            amount: Constant(gain),
            players: PlayerSet::One(AbilityController),
        },
    ) = (loss, gain)
    else {
        return None;
    };
    if *loss <= 0 || *gain <= 0 {
        return None;
    }
    Some(crate::compiler_triggers::source_entry_trigger_ast(
        None,
        None,
        vec![
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(*loss),
                recipient: EffectRecipient::OpponentsOfAbilityController,
            },
            EffectSpec::Primitive(EffectPrimitive::LifeGain {
                amount: NumberExpr::Constant(*gain),
                recipient: EffectRecipient::AbilityController,
            }),
        ],
    ))
}

fn entry_exile(target: &ir::TargetSpec, operation: &ir::Operation) -> Option<AbilityAst> {
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !first_target(objects)
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let controller = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController
            ))
        )
    };
    let ir::ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let [left, right] = filters.as_slice() else {
        return None;
    };
    let types = if controller(left) {
        right
    } else if controller(right) {
        left
    } else {
        return None;
    };
    let target = crate::ability_spec::one(TargetSpecPredicate::OpponentPermanentTypes(
        target_move::permanent_type_alternatives(types)?,
    ));
    let effect = EffectSpec::Primitive(EffectPrimitive::MoveTarget(
        ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        }
        .into(),
    ));
    let mut ability = crate::compiler_triggers::source_entry_trigger_ast(None, None, vec![effect]);
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ability else {
        return None;
    };
    targets.push(target);
    Some(ability)
}
