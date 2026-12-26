//! "If a creature you control would explore, instead ...": a keyword action
//! of your creatures with a body in its place (rule 614.1a).

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_content_magic::ReplacedAction;
use vizier_rules::RestrictionKind;

use super::{Lowered, Lowering, NodeAbility, NodeCapability};
use crate::oracle_node::bindings::EventAmount;
use crate::oracle_node::{NodeStatic, mechanic_cast, players};

pub(super) fn lower(
    lowering: &mut Lowering,
    action: ReplacedAction,
    event: &ir::ReplacementEvent,
    objects: &ir::ObjectFilter,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    if !your_creatures(objects) {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replaced action but of your creatures"),
        ));
    }
    let rest = match body.instructions.split_first() {
        Some((first, rest))
            if !rest.is_empty()
                && matches!(super::modification(first), Some(ir::EventChange::Cancel)) =>
        {
            rest
        }
        Some(_) | None => {
            return Err(lowering.refuse(
                "Program",
                body,
                NodeCapability::Engine("no event body in place of this action"),
            ));
        }
    };
    let alone = rest.iter().all(|instruction| repeats(action, instruction));
    let enclosing = std::mem::replace(&mut lowering.replaced_actor, true);
    let lowered = super::event_body::lower(lowering, rest, EventAmount::Unavailable);
    lowering.replaced_actor = enclosing;
    let lowered = lowered?;
    Ok(NodeAbility::Static(NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program: mechanic_cast::restriction(
            RestrictionKind::ReplaceKeywordActionWithBody,
            &[action.operand(), i64::from(alone)],
        ),
        grant: None,
        additional_costs: Vec::new(),
        event_body: Some(Box::new(lowered)),
    }))
}

fn your_creatures(objects: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = objects else {
        return false;
    };
    let creature =
        |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::CardType(CardType::Creature));
    let yours = |part: &ir::ObjectFilter| matches!(part, ir::ObjectFilter::ControlledBy(set) if players::is_controller(set));
    parts.len() == 2 && parts.iter().any(creature) && parts.iter().any(yours)
}

/// Whether `instruction` is the replaced action of the same creature.
fn repeats(action: ReplacedAction, instruction: &ir::Instruction) -> bool {
    let ir::Instruction::Effect {
        operation: ir::Operation::Keyword { action: taken, .. },
        ..
    } = instruction
    else {
        return false;
    };
    match action {
        ReplacedAction::Explore => matches!(
            taken,
            ir::KeywordAction::Explore {
                object: ir::ObjectRef::EventSubject,
                times: None,
            }
        ),
        ReplacedAction::Connive => matches!(
            taken,
            ir::KeywordAction::Connive {
                object: ir::ObjectRef::EventSubject,
                ..
            }
        ),
    }
}
