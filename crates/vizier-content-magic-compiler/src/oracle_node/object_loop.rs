//! Owner of a loop over objects (rules 608.2c and 608.2f). A body is a payment
//! or damage that `object_visits` owns, one Role attached to the object, one
//! creation of tokens for its controller or owner, or instructions that no
//! player decides anything in. The creations of all objects are one event, and
//! so is one instruction that only proposes events. Several instructions are
//! performed for one object, then for the next. Work is linear in the emitted
//! operations here and in the objects and created tokens when the program
//! runs.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType, choice_prefix,
};

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::{object_visits, player_loop, players, role};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: &ir::LoopBinding,
    body: &ir::Program,
) -> Lowered<()> {
    if let Some(lowered) = super::play_grant::to_owners(lowering, scope, instruction) {
        return lowered;
    }
    if let Some(lowered) = super::assimilate::each(lowering, scope, objects, binding.0, body) {
        return lowered;
    }
    if role::for_each_target(scope, objects, binding, body).is_some() {
        return Ok(());
    }
    if let Some(lowered) = role::for_each_object(lowering, scope, objects, binding, body) {
        return lowered;
    }
    if let Some(lowered) =
        object_visits::lower(lowering, scope, instruction, objects, binding.0, body)
    {
        return lowered;
    }
    if let ir::ObjectSet::Targets(slot) = objects
        && let Some((id, targets, maximum)) = scope.bindings.mixed_targets
        && id == slot.0
    {
        return target_visits(
            lowering,
            scope,
            instruction,
            (targets, maximum),
            binding.0,
            body,
        );
    }
    if creates_for_its_player(body, binding.0) {
        return creations(lowering, scope, instruction, objects, binding.0, body);
    }
    visits(lowering, scope, instruction, objects, binding.0, body)
}

/// The objects that the loop visits.
fn domain(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<Objects> {
    // "For each permanent destroyed this way, its controller draws a card":
    // the body asks only for players of the objects, so it can visit them as
    // they last existed (rules 608.2c and 608.2h). A card in exile has no
    // controller, so "for each creature exiled this way" visits them so too.
    if let ir::ObjectSet::Transition { result, phase } = objects
        && (matches!(phase, ir::ObjectPhase::Before)
            || super::receipt::exiled(scope, result.0)
            || super::move_results::exiled(scope, result.0))
        && super::receipt::tapped_set(scope, result.0).is_none()
        && scope.movers.contains(&result.0)
        && asks_only_players(body, binding)
        && let Some(set) =
            super::performed::departed(scope, result.0, Some(RegionKind::Battlefield))
    {
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    lowering.field("objects", |lowering| {
        super::objects::lower_objects(lowering, scope, objects)
    })
}

/// Whether each mention of the loop object is as "its controller" or "its
/// owner". One walk of the node.
pub(super) fn asks_only_players(node: &impl serde::Serialize, binding: u32) -> bool {
    let Ok(root) = serde_json::to_value(node) else {
        return false;
    };
    let Ok(looped) = serde_json::to_value(ir::ObjectRef::Bound(ir::LoopBinding(binding))) else {
        return false;
    };
    let mut nodes = vec![&root];
    while let Some(node) = nodes.pop() {
        if *node == looped {
            return false;
        }
        match node {
            serde_json::Value::Array(items) => nodes.extend(items),
            serde_json::Value::Object(fields) => {
                // "Its controller" and "its owner" hold the object as `args`.
                let player = fields.get("args") == Some(&looped)
                    && fields
                        .get("kind")
                        .is_some_and(|kind| kind == "ControllerOf" || kind == "OwnerOf");
                if !player {
                    nodes.extend(fields.values());
                }
            }
            serde_json::Value::Null
            | serde_json::Value::Bool(_)
            | serde_json::Value::Number(_)
            | serde_json::Value::String(_) => {}
        }
    }
    true
}

/// Whether the body is one creation of tokens by the controller or the owner
/// of the object.
fn creates_for_its_player(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players:
                        ir::PlayerSet::One(
                            ir::PlayerRef::ControllerOf(object) | ir::PlayerRef::OwnerOf(object),
                        ),
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(object.as_ref(), ir::ObjectRef::Bound(id) if id.0 == binding)
}

/// The instructions of one object, in a loop in which no player decides
/// anything. "Its controller" and "its owner" are the players of the object
/// as the visit found it (rule 608.2h).
fn visits(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each object");
    // `role` owns a Role attached to each object.
    let role = matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect { operation, .. }] if role::attached_role(operation).is_some()
    );
    if role || scope.loop_player.is_some() || scope.loop_object.is_some() {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let set = domain(lowering, scope, objects, binding, body)?;
    let Objects::Set(set, maximum) = set else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("a loop whose domain is one named object"),
        ));
    };
    // APNAP order of the controllers (rule 608.2f).
    let ordered = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: ordered,
        selector: SelectorKind::ObjectsByControllerInTurnOrder,
        inputs: vec![set],
        maximum,
    });
    // Whether the loop is the last instruction: nothing after it can read
    // what one visit recorded.
    let last = scope.final_step;
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let controller = players::query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        item,
    );
    let owner = players::query_player(scope, QueryKind::ObjectOwner, Capability::OwnerQuery, item);
    let extent = std::mem::replace(&mut scope.extent, Extent::Step);
    scope.loop_object = Some((binding, item));
    scope.visited_players = Some((binding, controller, owner));
    let lowered = lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    });
    scope.visited_players = None;
    scope.loop_object = None;
    scope.extent = extent;
    let operations = scope.emitter.close_block();
    lowered?;
    if !operations.iter().all(choice_prefix::completes) {
        let gap = NodeCapability::Engine("a decision inside a loop over objects");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    let creates = |kind: ProposalKind| {
        matches!(
            kind,
            ProposalKind::CreateToken | ProposalKind::CreateTokenCopy
        )
    };
    let batched = |kind: ProposalKind| {
        creates(kind)
            || matches!(
                kind,
                ProposalKind::ZoneMove | ProposalKind::LifeChange | ProposalKind::Damage
            )
    };
    let drawn = |kind: ProposalKind| matches!(kind, ProposalKind::Draw);
    let one_instruction = body.instructions.len() == 1;
    let each = Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    let one_event = only(&each, &creates) || one_instruction && only(&each, &batched);
    if one_event {
        scope.emitter.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        });
    } else if one_instruction && only(&each, &drawn) {
        // Cards are drawn one at a time (rule 121.2).
        scope.emitter.push(each);
    } else if !one_instruction && last {
        scope.emitter.push(each);
    } else if one_instruction {
        // The action of each object is one event with the others, which no
        // batch of proposals can hold.
        return Err(lowering.refuse("Instruction", instruction, steps));
    } else {
        let gap = NodeCapability::Engine("what the visits of a loop recorded, under one name");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    Ok(())
}

/// "For each of them": one pass for each target that is still legal, players
/// and objects together. A pass is performed whole before the next one, and
/// what it moved is read by its own later instructions only (rules 608.2c and
/// 608.2f). The loop is the last instruction.
///
/// Work: one pass for each target.
fn target_visits(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (targets, maximum): (Register, u16),
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each target");
    if !scope.final_step || scope.loop_player.is_some() || scope.loop_object.is_some() {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let ordered = scope.emitter.register(ValueType::TargetSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: ordered,
        selector: SelectorKind::TargetsByControllerInTurnOrder,
        inputs: vec![targets],
        maximum,
    });
    let item = scope.emitter.register(ValueType::Target);
    // What a pass moved has no name after the pass.
    let named = scope.batch_moves.keys().copied().collect::<BTreeSet<_>>();
    scope.emitter.open_block();
    scope.emitter.set_pass_block(true);
    let extent = std::mem::replace(&mut scope.extent, Extent::Step);
    scope.loop_object = Some((binding, item));
    let lowered = lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    });
    scope.loop_object = None;
    scope.extent = extent;
    scope.emitter.set_pass_block(false);
    let operations = scope.emitter.close_block();
    scope.batch_moves.retain(|result, _| named.contains(result));
    lowered?;
    if !operations.iter().all(choice_prefix::completes) {
        let gap = NodeCapability::Engine("a decision inside a loop over targets");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    scope.emitter.push(Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

/// Whether the operation reads, records, or proposes an event of an accepted
/// kind, and does nothing else.
fn only(operation: &Operation, accepted: &dyn Fn(ProposalKind) -> bool) -> bool {
    let all = |operations: &[Operation]| operations.iter().all(|inner| only(inner, accepted));
    if let Operation::ProposeEvent { kind, .. } = operation {
        return accepted(*kind);
    }
    if let Operation::ForEach { operations, .. } = operation {
        return all(operations);
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return all(then_operations) && all(else_operations);
    }
    matches!(operation, Operation::Capture { .. }) || choice_prefix::read_only(operation)
}

/// "For each permanent, its controller creates a token". The loop player of
/// the body is the controller of the object as it last existed (rule 608.2h).
fn creations(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each object");
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(creator),
                    tokens,
                    entry,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return Err(lowering.refuse("Instruction", instruction, steps));
    };
    let (kind, capability, object) = if let ir::PlayerRef::ControllerOf(object) = creator {
        (QueryKind::Controller, Capability::ControllerQuery, object)
    } else if let ir::PlayerRef::OwnerOf(object) = creator {
        (QueryKind::ObjectOwner, Capability::OwnerQuery, object)
    } else {
        return Err(lowering.refuse("Instruction", instruction, steps));
    };
    if !matches!(object.as_ref(), ir::ObjectRef::Bound(id) if id.0 == binding)
        || scope.loop_player.is_some()
    {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let among = !player_loop::alone(scope);
    if among && !player_loop::batches_among_effects(scope) {
        let gap = NodeCapability::Engine("one batch of several players within a sequence");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    // Each proposal of attackers replaces the same combat record.
    if entry
        .states
        .iter()
        .any(|state| matches!(state, ir::BattlefieldState::Attacking { .. }))
    {
        let gap = NodeCapability::Engine("several creations of attacking tokens in one event");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    let set = domain(lowering, scope, objects, binding, body)?;
    let Objects::Set(set, maximum) = set else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("a loop whose domain is one named object"),
        ));
    };
    let mark = scope.emitter.mark();
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let controller = players::query_player(scope, kind, capability, item);
    scope.loop_player = Some((binding, controller));
    let creator = ir::PlayerSet::One(ir::PlayerRef::Bound(ir::LoopBinding(binding)));
    let lowered = lowering.field("body", |lowering| {
        super::tokens::create(lowering, scope, operation, &creator, tokens, entry)
    });
    scope.loop_player = None;
    let operations = scope.emitter.close_block();
    lowered?;
    let each = Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    scope.emitter.push(if among {
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        }
    } else {
        each
    });
    super::performed::note(scope, result.0, operation, mark);
    Ok(())
}
