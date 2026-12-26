//! Cards outside the game (rule 400.11): a player chooses one that they own
//! there, and it comes into the game (rule 400.11b). The engine reads the
//! pool once and asks one private choice.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, DecisionKind, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation, Register,
    SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{choose_domain, filter, players};
use crate::gather::Gather as _;

/// One card from outside the game, or one of the `also` cards.
struct Take {
    predicate: ObjectPredicate,
    inputs: Vec<Register>,
    also: Option<Register>,
    top_of_library: bool,
    reveal: bool,
}

/// "A card you own from outside the game", put into the hand. An enclosing
/// optional instruction already states that the player may decline.
pub(super) fn wish(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    printed: &ir::ObjectFilter,
    reveal: bool,
) -> Lowered<()> {
    if !players::is_controller(actor) {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Slot("wish actor")));
    }
    let (predicate, inputs) = predicate(lowering, scope, printed)?;
    take(
        scope,
        Take {
            predicate,
            inputs,
            also: None,
            top_of_library: false,
            reveal,
        },
    );
    Ok(())
}

/// The predicate on the cards of the pool, with the registers that it reads.
fn predicate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectFilter,
) -> Lowered<(ObjectPredicate, Vec<Register>)> {
    // The engine holds each card of the pool as an object, so its name can be
    // read (rule 201.2).
    let reads = filter::Reads {
        computed: true,
        names: true,
        source: true,
        ..filter::Reads::default()
    };
    let lowered = lowering.field("filter", |lowering| {
        filter::lower_reading(lowering, scope, reads, printed)
    })?;
    if lowered.zone.is_some() {
        return Err(lowering.refuse(
            "ObjectFilter",
            printed,
            NodeCapability::Engine("zone of a card outside the game"),
        ));
    }
    let inputs = filter::registers(lowering, scope, lowered.inputs)?;
    let predicate = lowered
        .predicate
        .unwrap_or_else(|| ObjectPredicate::All(Vec::new()));
    Ok((predicate, inputs))
}

/// "You may reveal ... or choose ...": the "may" and the "up to one" of the
/// choice are one decision, which the choice asks (rule 608.2d). `None` is
/// another optional body.
pub(super) fn optional(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::WithSelections { steps, .. },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [step] = steps.as_slice() else {
        return None;
    };
    if !matches!(decider, ir::PlayerRef::AbilityController)
        || !matches!(step.count, ir::Count::UpTo(ir::Expr::Constant(1)))
        || !reads_outside(&step.objects)
    {
        return None;
    }
    Some(lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    }))
}

/// Whether the candidates of a selection can be outside the game.
pub(super) fn reads_outside(objects: &ir::ObjectSet) -> bool {
    if let ir::ObjectSet::Union(parts) = objects {
        return parts.iter().any(reads_outside);
    }
    matches!(objects, ir::ObjectSet::OutsideTheGame(_))
}

/// The parts of a pool: the one filter on the cards outside the game, and the
/// sets of cards in exile that are offered with them.
fn parts<'a>(
    objects: &'a ir::ObjectSet,
    outside: &mut Vec<&'a ir::ObjectFilter>,
    exiled: &mut Vec<ir::ObjectSet>,
) -> bool {
    if let ir::ObjectSet::Union(members) = objects {
        return members.iter().all(|member| parts(member, outside, exiled));
    }
    if let ir::ObjectSet::OutsideTheGame(filter) = objects {
        outside.push(filter);
        return true;
    }
    // A card of another zone would show what that zone holds. The engine
    // offers only the face-up cards of exile that the chooser owns.
    if let ir::ObjectSet::Zone {
        scope:
            scope @ (ir::ZoneScope::Shared(ir::EventZone::Exile)
            | ir::ZoneScope::Players {
                zone: ir::EventZone::Exile,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }),
        kind: kind @ ir::ObjectKind::Card,
        filter: ir::ObjectFilter::AllOf(conjuncts),
    } = objects
    {
        let face_up = |filter: &ir::ObjectFilter| {
            matches!(filter, ir::ObjectFilter::Not(inner)
                if matches!(**inner, ir::ObjectFilter::State(ir::ObjectState::FaceDown)))
        };
        if conjuncts.iter().any(face_up) {
            let rest = conjuncts.iter().filter(|part| !face_up(part)).cloned();
            exiled.push(ir::ObjectSet::Zone {
                scope: scope.clone(),
                kind: kind.clone(),
                filter: ir::ObjectFilter::AllOf(rest.gather()),
            });
            return true;
        }
    }
    false
}

/// The zone that takes the chosen card: its owner's hand, or the top of the
/// chooser's library.
fn to_library_top(
    lowering: &mut Lowering,
    action: &ir::Operation,
    destination: &ir::MovementDestination,
) -> Lowered<bool> {
    if let ir::MovementDestination::OwnersHand(arrival) = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Ok(false);
    }
    if let ir::MovementDestination::Library {
        position: ir::LibraryPosition::Top,
        order: ir::MovementOrder::DestinationDefault,
        arrival,
    } = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        return Ok(true);
    }
    Err(lowering.refuse(
        "Operation",
        action,
        NodeCapability::Engine("destination of a card from outside the game"),
    ))
}

/// "Choose a card you own from outside the game and put it into your hand"
/// (rule 608.2d). The choice and the move are one engine step.
pub(super) fn selection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    steps: &[ir::SelectionStep],
    action: &ir::Operation,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap: &'static str| {
        Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)))
    };
    let [step] = steps else {
        return refuse(lowering, "several choices from outside the game");
    };
    if !step.constraints.is_empty() {
        return refuse(lowering, "constraint on cards from outside the game");
    }
    if !matches!(
        &step.chooser,
        ir::SelectionChooser::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        return refuse(lowering, "choice from outside the game by another player");
    }
    // A chosen card comes alone, so a number above one asks more choices.
    let optional = match &step.count {
        ir::Count::Exactly(ir::Expr::Constant(1))
        | ir::Count::AsManyAsCan(ir::Expr::Constant(1)) => false,
        ir::Count::UpTo(ir::Expr::Constant(1)) => true,
        ir::Count::Exactly(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::UpTo(_)
        | ir::Count::AnyNumber
        | ir::Count::All
        | ir::Count::AtLeast(_)
        | ir::Count::Between { .. }
        | ir::Count::PerPlayer { .. } => {
            return refuse(lowering, "choice of several cards outside the game");
        }
    };
    let ir::Operation::Move {
        objects: ir::ObjectSet::Prepared(moved),
        destination,
        qualifiers,
    } = action
    else {
        return refuse(lowering, "use of cards outside the game without a move");
    };
    if moved.0 != step.binding.0 || !qualifiers.is_empty() {
        return refuse(lowering, "use of cards outside the game without a move");
    }
    let top_of_library = to_library_top(lowering, action, destination)?;
    let (mut outside, mut exiled) = (Vec::new(), Vec::new());
    if !parts(&step.objects, &mut outside, &mut exiled) {
        return refuse(
            lowering,
            "pool of another zone beside cards outside the game",
        );
    }
    let &[printed] = outside.as_slice() else {
        return refuse(lowering, "several pools outside the game");
    };
    // A player who takes a card for a stated quality shows that card. The
    // cards of any quality stay private.
    let reveal = !matches!(printed, ir::ObjectFilter::Any);
    let (predicate, inputs) = predicate(lowering, scope, printed)?;
    let mut also = None;
    for part in exiled {
        let chooser = choose_domain::Chooser {
            register: scope.controller(),
            controller: true,
        };
        let next = choose_domain::candidates(lowering, scope, chooser, &part)?;
        also = Some(match also {
            None => next,
            Some(set) => union(scope, set, next),
        });
    }
    let answer = optional.then(|| {
        let answer = offer(scope);
        scope.emitter.open_block();
        answer
    });
    take(
        scope,
        Take {
            predicate,
            inputs,
            also,
            top_of_library,
            reveal,
        },
    );
    if let Some(condition) = answer {
        let then_operations = scope.emitter.close_block();
        scope.emitter.push(Operation::If {
            condition,
            then_operations,
            else_operations: Vec::new(),
        });
    }
    Ok(())
}

/// Whether the controller takes a card, for "up to one".
fn offer(scope: &mut Scope) -> Register {
    let player = scope.controller();
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let answer = scope.emitter.register(ValueType::Bool);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::BooleanOptions,
        inputs: Vec::new(),
        maximum: 2,
    });
    scope.emitter.push(Operation::Choose {
        out: answer,
        player,
        options,
        kind: DecisionKind::Boolean,
        continuation_slot,
        maximum: 1,
    });
    answer
}

fn union(scope: &mut Scope, first: Register, second: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![first, second],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

fn take(scope: &mut Scope, take: Take) {
    let player = scope.controller();
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::ChooseOutsideCard {
        player,
        predicate: take.predicate,
        inputs: take.inputs,
        also: take.also,
        top_of_library: take.top_of_library,
        reveal: take.reveal,
        continuation_slot,
    });
}
