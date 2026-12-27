//! Rule 603.4. Recount cards above the source at both checks of
//! the intervening condition, before offering its optional return.
use super::{
    context::{Lowered, Lowering},
    frame::{NodeAbility, NodeBody, NodeTriggered},
    trigger::NodeTrigger,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

pub(super) fn lower(
    lowering: &Lowering,
    trigger: &Lowered<NodeTrigger>,
    ability: &ir::Ability,
) -> Option<NodeAbility> {
    if lowering.zones.as_deref() != Some(&[crate::AbilityZone::Graveyard]) {
        return None;
    }
    let count = minimum(ability)?;
    Some(NodeAbility::Triggered(Box::new(NodeTriggered {
        trigger: trigger.as_ref().ok()?.clone(),
        zones: lowering.zones.clone(),
        condition: Some(
            crate::compiler_ordered_zones::ordered_creatures_above_source_condition(count),
        ),
        body: NodeBody::from_program(crate::compiler_ordered_zones::optional_return_program()),
    })))
}

pub(crate) fn minimum(ability: &ir::Ability) -> Option<i64> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            },
        intervening_if: Some(condition),
        limits: ir::TriggerLimits {
            total: None,
            per_turn: None,
        },
        announcement,
        body,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    if announcement.modes.is_some() || !announcement.targets.is_empty() {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    destination,
                    qualifiers,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !qualifiers.is_empty() || !returned_to_battlefield(destination) {
        return None;
    }
    creatures_above_source(condition)
}

pub(crate) fn creatures_above_source(condition: &ir::Condition) -> Option<i64> {
    let ir::Condition::GraveyardPosition {
        player: ir::PlayerRef::AbilityController,
        card: ir::ObjectRef::Source,
        above: ir::ObjectFilter::CardType(CardType::Creature),
        comparison: ir::Comparison::GreaterOrEqual,
        amount: ir::Expr::Constant(amount),
    } = condition
    else {
        return None;
    };
    (*amount > 0).then_some(*amount)
}

pub(crate) fn returned_to_battlefield(destination: &ir::MovementDestination) -> bool {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return false;
    };
    matches!(
        controller,
        ir::EntryController::Player(ir::PlayerRef::AbilityController)
    ) && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
}
