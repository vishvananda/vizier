//! Rule 707. The creation effect supplies the copy exception. Delayed
//! exile follows only the token made by this particular creation.
use super::{
    context::{Host, Lowered, Lowering},
    frame::{NodeAbility, NodeBody, NodeTriggered},
    group,
    trigger::NodeTrigger,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{ProgramKind, ScheduleBoundaryKind, ScheduleStep};

fn single_copy(operation: &ir::Operation) -> Option<(&ir::ObjectRef, &[ir::CopyException])> {
    let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        tokens,
        entry,
    } = operation
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount: ir::Expr::Constant(1),
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Copy { object, exceptions },
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    if entry.controller.is_some()
        || !entry.states.is_empty()
        || !entry.counters.is_empty()
        || entry.tapped
    {
        return None;
    }
    Some((object, exceptions))
}

pub(super) fn activated(
    lowering: &Lowering,
    program: &ir::Program,
    capture_source: bool,
) -> Option<NodeBody> {
    use vizier_content_magic::token_copy_program;
    let [ir::Instruction::Effect { operation, result }, rest @ ..] =
        program.instructions.as_slice()
    else {
        return None;
    };
    let (ir::ObjectRef::Source, exceptions) = single_copy(operation)? else {
        return None;
    };
    if !lowering.source_creature
        && lowering.host != Some(Host::Typed(crate::PermanentType::Creature))
    {
        return None;
    }
    let mut token = crate::compiler_token_copy::creature_copy_token();
    token.self_reference_is_creature = true;
    let mut body = match (exceptions, rest) {
        ([], []) => NodeBody::from_program(token_copy_program::plain_source_copy()),
        (
            [ir::CopyException::AddAbilities(added)],
            [
                ir::Instruction::Effect {
                    operation: delay, ..
                },
            ],
        ) if super::delayed::exile_created_at_end(delay, result.0) => {
            let keyword = match added.as_slice() {
                [ir::Ability::Keyword(ir::Keyword::Haste)] => crate::GrantedKeyword::Haste,
                [ir::Ability::Keyword(ir::Keyword::Flying)] => crate::GrantedKeyword::Flying,
                _ => return None,
            };
            token.keywords.push(keyword);
            let mut body = NodeBody::from_program(token_copy_program::program(
                keyword.runtime_tag(),
                false,
                ScheduleBoundaryKind::any(ScheduleStep::End),
                ProgramKind::Resolution,
            ));
            let movement = crate::compiler_schedule::linked_captured_object_move_program(
                crate::ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: crate::ZoneMovePlacement::Top,
                },
                true,
            );
            body.scheduled = Some(Box::new(group::scheduled_part(
                crate::TriggerStep::End,
                movement,
            )));
            body
        }
        _ => return None,
    };
    if capture_source {
        token_copy_program::capture_source(&mut body.program);
    }
    body.tokens.push(token);
    Some(body)
}

pub(super) fn attached(
    lowering: &Lowering,
    observed: &Lowered<NodeTrigger>,
    ability: &ir::Ability,
) -> Option<NodeAbility> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Turn {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                point: ir::TurnPoint::UpkeepBegins,
            },
        intervening_if: None,
        announcement,
        limits,
        body,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    if !lowering.battlefield_only()
        || lowering.host != Some(Host::Typed(crate::PermanentType::Creature))
        || limits.total.is_some()
        || limits.per_turn.is_some()
        || announcement.modes.is_some()
        || !announcement.targets.is_empty()
    {
        return None;
    }
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return None;
    };
    let (ir::ObjectRef::AttachedToCurrentOrLastKnown(aura), []) = single_copy(operation)? else {
        return None;
    };
    if !matches!(aura.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    let mut trigger = observed.as_ref().ok()?.clone();
    trigger.spec.subject = crate::TriggerSubject::AttachedObject;
    // The host is read through the Aura at resolution, including the
    // relation recorded for a simultaneous departure (608.2h).
    let mut body =
        NodeBody::from_program(vizier_content_magic::attached_token_copy_program::program());
    body.tokens
        .push(crate::compiler_token_copy::creature_copy_token());
    Some(NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger,
        body,
        zones: None,
    })))
}
