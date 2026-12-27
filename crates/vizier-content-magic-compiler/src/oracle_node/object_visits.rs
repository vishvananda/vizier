//! A loop over objects that visits each one (rules 608.2c and 608.2f).
//!
//! "... for each creature, its controller sacrifices it unless they pay": in
//! the turn order of the controllers, each is asked to pay for each object. A
//! visit only pays or adds its object to what the loop gathers, and one event
//! after the last choice takes the gathered objects. A body that only deals
//! damage is one damage event with a part for each object.
//!
//! Work: one sort of the objects by controller, one pass over them and one
//! over what the loop gathers.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, GATHERED_OBJECTS_CAPTURE, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
    choice_prefix,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::flow::{Payment, tests_payment};
use super::objects::Objects;
use super::{movement, objects, operation, players, receipt};

/// What happens to each object that nobody paid for.
#[derive(Clone, Copy)]
enum Unpaid {
    Sacrifice,
    ReturnToHand,
}

/// The payment that a visit offers for its object.
struct Offer<'a> {
    receipt: &'a ir::ResultId,
    /// Whether the controller pays, and not the owner.
    controller: bool,
    cost: &'a ir::Cost,
    condition_holds: &'a ir::Program,
    otherwise: &'a ir::Program,
    unpaid: Unpaid,
}

/// The lowering of a body that offers a payment for its object or only deals
/// damage. The result is `None` for every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
        || scope.loop_object.is_some()
    {
        return None;
    }
    if let Some(lowered) =
        super::visit_unpaid::lower(lowering, scope, instruction, domain, binding, body)
    {
        return Some(lowered);
    }
    if let Some(offer) = offer(body, binding) {
        return Some(offered(
            lowering,
            scope,
            instruction,
            domain,
            binding,
            &offer,
        ));
    }
    let [
        ir::Instruction::Effect {
            operation: damage @ ir::Operation::DealDamage { .. },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some(one_damage_event(
        lowering,
        scope,
        instruction,
        domain,
        binding,
        damage,
    ))
}

fn offer(body: &ir::Program, binding: u32) -> Option<Offer<'_>> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player,
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let bound =
        |object: &ir::ObjectRef| matches!(object, ir::ObjectRef::Bound(id) if id.0 == binding);
    let controller = if let ir::PlayerRef::ControllerOf(object) = player
        && bound(object)
    {
        true
    } else if let ir::PlayerRef::OwnerOf(object) = player
        && bound(object)
    {
        false
    } else {
        return None;
    };
    let [ir::Instruction::Effect { operation, .. }] = then.instructions.as_slice() else {
        return None;
    };
    if tests_payment(condition, result) != Some(true) || !otherwise.instructions.is_empty() {
        return None;
    }
    let itself =
        |objects: &ir::ObjectSet| matches!(objects, ir::ObjectSet::One(object) if bound(object));
    let unpaid = if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
        objects,
        choose: None,
    } = operation
        && bound(object)
        && itself(objects)
    {
        Unpaid::Sacrifice
    } else if let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = operation
        && qualifiers.is_empty()
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && itself(objects)
    {
        Unpaid::ReturnToHand
    } else {
        return None;
    };
    Some(Offer {
        receipt: result,
        controller,
        cost,
        condition_holds: then,
        otherwise,
        unpaid,
    })
}

/// The objects of the loop, which must be a set.
fn visited(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::ObjectSet,
) -> Lowered<(Register, u16)> {
    let lowered = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, domain)
    })?;
    let Objects::Set(set, maximum) = lowered else {
        return Err(lowering.refuse(
            "ObjectSet",
            domain,
            NodeCapability::Slot("object loop domain"),
        ));
    };
    Ok((set, maximum))
}

fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::ObjectSet,
    binding: u32,
    offer: &Offer<'_>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)))
    };
    let Some(skipped) =
        receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return refuse(lowering, receipt::GATHERED_SETS_SPENT);
    };
    let (set, maximum) = visited(lowering, scope, domain)?;
    let ordered = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: ordered,
        selector: SelectorKind::ObjectsByControllerInTurnOrder,
        inputs: vec![set],
        maximum,
    });
    // The gathered set exists when every player pays.
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let (kind, capability) = if offer.controller {
        (QueryKind::Controller, Capability::ControllerQuery)
    } else {
        (QueryKind::ObjectOwner, Capability::OwnerQuery)
    };
    let payer = players::query_player(scope, kind, capability, item);
    scope.loop_player = Some((binding, payer));
    let bound = ir::PlayerRef::Bound(ir::LoopBinding(binding));
    let pair = Payment {
        receipt: offer.receipt.0,
        player: &bound,
        cost: offer.cost,
        optional: true,
        negated: true,
        then: offer.condition_holds,
        otherwise: offer.otherwise,
        last: false,
    };
    let none = accepted_payment::Taken::default();
    let skip = |_: &mut Lowering, scope: &mut Scope| {
        scope.emitter.push(Operation::Capture {
            capture_tag: skipped,
            value: item,
        });
        Ok(())
    };
    // Mana and what a payer gives up are gathered. Life is paid in the visit,
    // so each later visit reads the life total that is left (rule 119.4).
    let lowered =
        accepted_payment::gathering(lowering, scope, &pair, none, (&|_, _| Ok(()), &skip)).or_else(
            || {
                let visit = (&pair, item);
                accepted_payment::for_object(lowering, scope, visit, (&|_, _| Ok(()), &skip))
                    .map(|lowered| lowered.map(|()| accepted_payment::Taken::default()))
            },
        );
    scope.loop_player = None;
    let operations = scope.emitter.close_block();
    let Some(lowered) = lowered else {
        return refuse(lowering, "payment gathered from several players");
    };
    let gathered = lowered?;
    scope.emitter.push(Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    // What the payments give up leaves before the consequence of the others.
    accepted_payment::take_gathered(scope, gathered);
    let unpaid = receipt::load(scope, skipped, ValueType::ObjectSet);
    match offer.unpaid {
        Unpaid::Sacrifice => operation::apply(
            scope,
            ActionKind::BatchSacrifice,
            vec![unpaid],
            MAXIMUM_BOUNDED_ITEMS,
        ),
        Unpaid::ReturnToHand => return_to_hands(scope, unpaid),
    }
    Ok(())
}

/// The objects return to their owners' hands at the same time.
fn return_to_hands(scope: &mut Scope, set: Register) {
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.open_block();
    let owner = players::query_player(scope, QueryKind::ObjectOwner, Capability::OwnerQuery, item);
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(owner));
    let target = objects::as_target(scope, item);
    let controller = scope.controller();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs: vec![target, hand, controller],
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: set,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }],
    });
}

/// Damage for each object. The numbers are all read before the one event.
fn one_damage_event(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::ObjectSet,
    binding: u32,
    damage: &ir::Operation,
) -> Lowered<()> {
    let (set, maximum) = visited(lowering, scope, domain)?;
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    scope.loop_object = Some((binding, item));
    let lowered = lowering.field("body", |lowering| {
        operation::lower_operation(lowering, scope, damage)
    });
    scope.loop_object = None;
    let operations = scope.emitter.close_block();
    lowered?;
    if !operations.iter().all(only_damage) {
        let gap = NodeCapability::Engine("steps for each object");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: set,
            item,
            maximum,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }],
    });
    Ok(())
}

/// Whether the operation reads, or deals damage, and does nothing else.
fn only_damage(operation: &Operation) -> bool {
    choice_prefix::read_only(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )
        || matches!(operation, Operation::ForEach { operations, .. } if operations.iter().all(only_damage))
}
