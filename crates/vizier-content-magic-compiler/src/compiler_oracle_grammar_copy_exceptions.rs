//! Copy the holder's values with explicit exceptions and a captured cleanup.

use oracle_ir_grammar::model::ir;

use super::super::keywords;
use super::{Lowered, delayed_events, single_operation, unannounced};

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source_type: Option<crate::PermanentType>,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet};
    if source_type != Some(crate::PermanentType::Creature) || !unannounced(announcement) {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::CreateTokens {
                    players: PlayerSet::One(AbilityController),
                    tokens,
                    entry,
                },
            result,
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe:
                ir::TokenRecipe::Copy {
                    object: ObjectRef::Source,
                    exceptions,
                },
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let [ir::CopyException::AddAbilities(added)] = exceptions.as_slice() else {
        return None;
    };
    let [ir::Ability::Keyword(keyword)] = added.as_slice() else {
        return None;
    };
    if entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    let Operation::Move {
        objects: ir::ObjectSet::Created(created),
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = single_operation(delayed_events::next_end_step(delayed)?)?
    else {
        return None;
    };
    if created.0 != result.0
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    Some(crate::compiler_activated::token_copy::source_copy(
        activation,
        additional.into_iter().collect(),
        keywords::granted_flag(keyword)?,
    ))
}

/// One unmodified copy of the activating creature, with no delayed move.
pub(super) fn activated_plain_source_copy(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source_type: Option<crate::PermanentType>,
) -> Option<Lowered> {
    use ir::{ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet};
    if source_type != Some(crate::PermanentType::Creature) || !unannounced(announcement) {
        return None;
    }
    let Operation::CreateTokens {
        players: PlayerSet::One(AbilityController),
        tokens,
        entry,
    } = single_operation(body)?
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe:
                ir::TokenRecipe::Copy {
                    object: ObjectRef::Source,
                    exceptions,
                },
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    if !exceptions.is_empty()
        || entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    let (activation, additional) = super::activation::fixed_cost(cost, limits)?;
    let mut token = crate::compiler_token_copy::creature_copy_token();
    token.self_reference_is_creature = true;
    Some((
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs: additional.into_iter().collect(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![crate::EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::Constant(1),
                token,
            }],
            duration: None,
        },
        "activated.create_source_copy_token",
        "object.activated_source_copy_token",
    ))
}

pub(super) fn combat_trigger(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{Instruction::Effect, ObjectRef, Operation, PlayerRef::AbilityController, PlayerSet};
    if !unannounced(announcement)
        || !matches!(
            event,
            ir::EventSpec::Turn {
                players: PlayerSet::One(AbilityController),
                point: ir::TurnPoint::CombatBegins,
            }
        )
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::CreateTokens {
                    players: PlayerSet::One(AbilityController),
                    tokens,
                    entry,
                },
            result,
        },
        Effect {
            operation: delayed, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
    {
        return None;
    }
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe:
                ir::TokenRecipe::Copy {
                    object: ObjectRef::Source,
                    exceptions,
                },
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    let [
        ir::CopyException::AddAbilities(added),
        ir::CopyException::RemoveAbilities(ir::AbilityPattern::Mechanic(ir::Mechanic::Soulbond)),
    ] = exceptions.as_slice()
    else {
        return None;
    };
    let [ir::Ability::Keyword(keyword)] = added.as_slice() else {
        return None;
    };
    let (ir::TurnPoint::CombatEnds, cleanup) = delayed_events::turn_step_payload(delayed)? else {
        return None;
    };
    let Operation::Move {
        objects: ir::ObjectSet::Created(created),
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = single_operation(cleanup)?
    else {
        return None;
    };
    (created.0 == result.0
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty())
    .then_some(())?;
    Some(crate::compiler_token_copy_exceptions::combat_self_copy(
        keywords::granted_flag(keyword)?,
    ))
}
