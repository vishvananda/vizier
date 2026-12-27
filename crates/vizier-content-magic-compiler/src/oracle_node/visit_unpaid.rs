//! "... unless [a player] pays" for each object, where the consequence is a
//! later instruction that reads the objects that nobody paid for (rules
//! 118.12a and 608.2c). Each visit asks its payer and gathers the object of a
//! refusal. The later instruction acts on that set with one event.
//!
//! The payer answers by picking the object, so each question names it.
//!
//! "... unless its controller has you draw a card" is the same offer. The
//! cards of all accepted offers are drawn after the last answer, which is what
//! the ruling of Decoy Gambit states.
//!
//! Work: one sort of the objects by their payer (one pass for each player for
//! owners) and one pass over them.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_OBJECTS_CAPTURE, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    ProposalKind, QueryKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::{Payment, accepted_payment};
use super::objects::Objects;
use super::{objects, players, receipt};

/// Who answers the offer of a visit.
#[derive(Clone, Copy)]
enum Payer {
    Controller,
    Owner,
    You,
}

struct Offer<'a> {
    receipt: u32,
    payer: Payer,
    cost: &'a ir::Cost,
    /// Whether an accepted offer lets "you" draw a card.
    draws: bool,
}

/// The lowering of a loop whose body only offers a payment. The result is
/// `None` for every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let offer = offer(body, binding)?;
    Some(visit(lowering, scope, instruction, domain, binding, &offer))
}

/// The payer that names the object of the visit, or "you".
fn payer(player: &ir::PlayerRef, binding: u32) -> Option<Payer> {
    let bound =
        |object: &ir::ObjectRef| matches!(object, ir::ObjectRef::Bound(id) if id.0 == binding);
    if let ir::PlayerRef::ControllerOf(object) = player
        && bound(object)
    {
        return Some(Payer::Controller);
    }
    if let ir::PlayerRef::OwnerOf(object) = player
        && bound(object)
    {
        return Some(Payer::Owner);
    }
    matches!(player, ir::PlayerRef::AbilityController).then_some(Payer::You)
}

fn offer(body: &ir::Program, binding: u32) -> Option<Offer<'_>> {
    let [only] = body.instructions.as_slice() else {
        return None;
    };
    // "That player" of the object is written as a loop over one player.
    let (effect, named) = if let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::One(one),
        binding: player,
        body,
        starting_with: None,
        in_chosen_direction: false,
    } = only
    {
        let [effect] = body.instructions.as_slice() else {
            return None;
        };
        (effect, Some((player.0, payer(one, binding)?)))
    } else {
        (only, None)
    };
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::PayCost {
                player,
                cost,
                optional: true,
            },
    } = effect
    else {
        return None;
    };
    let payer = match named {
        Some((bound, payer)) => {
            matches!(player, ir::PlayerRef::Bound(id) if id.0 == bound).then_some(payer)?
        }
        None => payer(player, binding)?,
    };
    Some(Offer {
        receipt: result.0,
        payer,
        cost,
        draws: draws_a_card(cost),
    })
}

/// "Has you draw a card".
fn draws_a_card(cost: &ir::Cost) -> bool {
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                amount: ir::Expr::Constant(1),
            },
            ..
        }]
    )
}

/// "You" draw one card for each member of the set.
fn draw_for_each(scope: &mut Scope, accepted: Register) {
    let amount = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: amount,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![accepted],
    });
    let you = scope.controller();
    scope.emitter.require(Capability::DrawProposal);
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs: vec![you, amount],
    });
}

fn visit(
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
    // The gathered sets exist when every player pays.
    let Some(unpaid) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return refuse(lowering, receipt::GATHERED_SETS_SPENT);
    };
    let accepted_set = if offer.draws {
        let Some(tag) =
            receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
        else {
            return refuse(lowering, receipt::GATHERED_SETS_SPENT);
        };
        Some(tag)
    } else {
        None
    };
    let ordered = match offer.payer {
        Payer::You => set,
        Payer::Controller => {
            let ordered = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: ordered,
                selector: SelectorKind::ObjectsByControllerInTurnOrder,
                inputs: vec![set],
                maximum,
            });
            ordered
        }
        Payer::Owner => {
            let Some(tag) =
                receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
            else {
                return refuse(lowering, receipt::GATHERED_SETS_SPENT);
            };
            by_owner(scope, set, maximum, tag);
            receipt::load(scope, tag, ValueType::ObjectSet)
        }
    };
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let body = answer(
        lowering,
        scope,
        binding,
        offer,
        item,
        (unpaid, accepted_set),
    );
    scope.loop_player = None;
    let operations = scope.emitter.close_block();
    let Some(body) = body else {
        return refuse(lowering, "this payment for one object of a loop");
    };
    body?;
    scope.emitter.push(Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    if let Some(tag) = accepted_set {
        let accepted = receipt::load(scope, tag, ValueType::ObjectSet);
        draw_for_each(scope, accepted);
    }
    scope.unpaid_sets.insert(offer.receipt, unpaid);
    Ok(())
}

/// The objects of each player in turn order, by their owner (rule 101.4).
fn by_owner(scope: &mut Scope, set: Register, maximum: u16, capture_tag: u16) {
    let every = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    let owned = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: owned,
        selector: SelectorKind::ObjectsInSetOwnedByPlayer,
        inputs: vec![set, item],
        maximum,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag,
        value: owned,
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: every,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

/// The question of one visit.
fn answer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    binding: u32,
    offer: &Offer<'_>,
    item: Register,
    (unpaid, accepted_set): (u16, Option<u16>),
) -> Option<Lowered<()>> {
    let kind = match offer.payer {
        Payer::Controller => Some((QueryKind::Controller, Capability::ControllerQuery)),
        Payer::Owner => Some((QueryKind::ObjectOwner, Capability::OwnerQuery)),
        Payer::You => None,
    };
    let player = match kind {
        Some((kind, capability)) => players::query_player(scope, kind, capability, item),
        None => scope.controller(),
    };
    let refused = |_: &mut Lowering, scope: &mut Scope| {
        scope.emitter.push(Operation::Capture {
            capture_tag: unpaid,
            value: item,
        });
        Ok(())
    };
    if let Some(tag) = accepted_set {
        let accepted = accepted_payment::picks(scope, player, item);
        return Some(accepted_payment::branch_on(
            lowering,
            scope,
            accepted,
            |_, scope| {
                scope.emitter.push(Operation::Capture {
                    capture_tag: tag,
                    value: item,
                });
                Ok(())
            },
            refused,
        ));
    }
    let bound = match offer.payer {
        Payer::Controller | Payer::Owner => {
            scope.loop_player = Some((binding, player));
            ir::PlayerRef::Bound(ir::LoopBinding(binding))
        }
        Payer::You => ir::PlayerRef::AbilityController,
    };
    let nothing = ir::Program {
        instructions: Vec::new(),
    };
    let pair = Payment {
        receipt: offer.receipt,
        player: &bound,
        cost: offer.cost,
        optional: true,
        negated: true,
        then: &nothing,
        otherwise: &nothing,
        last: false,
    };
    accepted_payment::for_object(lowering, scope, (&pair, item), (&|_, _| Ok(()), &refused))
}
