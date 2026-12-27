//! A selection that chance makes (CR 608.2d offers no choice here): each
//! step draws from a set that a register holds, and the action reads the
//! drawn objects as its prepared set.
//!
//! The engine draws from the match's one random source. Fewer objects than
//! the count takes all of them, and no object draws nothing (rule 609.3).
//! "Destroy one of them at random" of objects that no target names draws
//! only among those without indestructible (official rulings of Chaos
//! Defiler and Haphazard Bombardment).
//! Work: one scan of each step's domain.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate,
    Operation, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::operation::{apply, lower_operation};
use super::{card_choice, card_sets, movement, players, values, zone_groups};

/// The objects that chance drew for one selection.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pick {
    pub(super) objects: Register,
    pub(super) maximum: u16,
}

/// The draws of the selection that is being lowered, by its binding.
pub(super) type Picks = BTreeMap<u32, Pick>;

/// Draw each step, then lower the action that reads the drawn objects.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    steps: &[ir::SelectionStep],
    action: &ir::Operation,
) -> Lowered<()> {
    let outer = scope.random_picks.clone();
    let mut result = Ok(());
    let spare = matches!(action, ir::Operation::Destroy { .. }) && !scope.bindings.announces();
    for step in steps {
        result = draw(lowering, scope, step, spare);
        if result.is_err() {
            break;
        }
    }
    if result.is_ok() {
        result = lowering.field("action", |lowering| {
            lower_operation(lowering, scope, action)
        });
    }
    scope.random_picks = outer;
    result
}

/// `spare` leaves the objects with indestructible out of the draw.
fn draw(
    lowering: &mut Lowering,
    scope: &mut Scope,
    step: &ir::SelectionStep,
    spare: bool,
) -> Lowered<()> {
    if let Some(constraint) = step.constraints.first() {
        return Err(lowering.refuse(
            "SelectionConstraint",
            constraint,
            NodeCapability::Engine("constraint on a chosen set"),
        ));
    }
    let (ir::Count::Exactly(count) | ir::Count::AsManyAsCan(count)) = &step.count else {
        return Err(lowering.refuse(
            "Count",
            &step.count,
            NodeCapability::Engine("random selection of a chosen number"),
        ));
    };
    let mut domain = lowering.field("objects", |lowering| {
        candidates(lowering, scope, &step.objects)
    })?;
    if spare {
        domain = destructible(scope, domain);
    }
    let maximum = if let ir::Expr::Constant(count) = count {
        u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
            .unwrap_or(MAXIMUM_BOUNDED_ITEMS)
    } else {
        MAXIMUM_BOUNDED_ITEMS
    };
    let amount = lowering.field("count", |lowering| {
        values::nonnegative(lowering, scope, count)
    })?;
    let controller = scope.controller();
    let yes = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: yes,
        value: true,
    });
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    // The count is required, and chance takes the place of the player.
    apply(
        scope,
        ActionKind::ObjectSelection,
        vec![controller, domain, amount, yes, yes],
        maximum,
    );
    let drawn = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: drawn,
        capture_tag: SELECTED_OBJECTS_CAPTURE,
    });
    scope.random_picks.insert(
        step.binding.0,
        Pick {
            objects: drawn,
            maximum,
        },
    );
    Ok(())
}

/// The objects of a set that have no indestructible.
fn destructible(scope: &mut Scope, objects: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects,
        predicate: ObjectPredicate::Not(Box::new(ObjectPredicate::Keyword(
            crate::GrantedKeyword::Indestructible.runtime_tag(),
        ))),
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// Draw one step that the compiler states for itself, and give its set.
pub(super) fn drawn_step(
    lowering: &mut Lowering,
    scope: &mut Scope,
    step: &ir::SelectionStep,
) -> Lowered<Register> {
    draw(lowering, scope, step, false)?;
    match scope.random_picks.remove(&step.binding.0) {
        Some(pick) => Ok(pick.objects),
        None => Err(lowering.refuse(
            "SelectionStep",
            step,
            NodeCapability::Engine("random selection without a drawn set"),
        )),
    }
}

/// The set that one step draws from.
pub(super) fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<Register> {
    if let Some(cards) = card_sets::read(lowering, scope, objects) {
        return cards;
    }
    if let Some(cards) = card_choice::domain(objects) {
        return card_choice::candidates(lowering, scope, cards);
    }
    match zone_groups::lower_objects(lowering, scope, objects)? {
        Objects::Set(set, _) => Ok(set),
        Objects::One(object) => {
            let set = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.push(Operation::AsObjectSet {
                out: set,
                input: object,
            });
            Ok(set)
        }
    }
}

/// The binding of the draw of a seek, which no printed selection uses.
const SOUGHT: u32 = u32::MAX - 1;

/// Seek, a digital instruction: a card drawn at random from the library
/// cards that match goes to its owner's hand, with no reveal and no
/// shuffle. It is a chance selection and a move, so the outcome is recorded
/// randomness that names no card. Work: one scan of the library.
pub(super) fn seek(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Seek {
        actor,
        cards,
        count,
        top,
    } = operation
    else {
        unreachable!("the caller selects Seek");
    };
    let refuse = |lowering: &mut Lowering, gap| {
        lowering.refuse("Operation", operation, NodeCapability::Engine(gap))
    };
    if top.is_some() {
        return Err(refuse(
            lowering,
            "random choice among only the top cards of a library",
        ));
    }
    let [filter] = cards.as_slice() else {
        return Err(refuse(
            lowering,
            "one draw for each of several filters that never draws a card twice",
        ));
    };
    if !matches!(actor, ir::PlayerSet::One(..)) {
        return Err(refuse(lowering, "seek by each of several players"));
    }
    let step = ir::SelectionStep {
        binding: ir::SelectionId(SOUGHT),
        chooser: ir::SelectionChooser::Chance,
        objects: ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library,
                players: actor.clone(),
            },
            kind: ir::ObjectKind::Card,
            filter: filter.clone(),
        },
        count: ir::Count::AsManyAsCan(count.clone()),
        constraints: Vec::new(),
    };
    draw(lowering, scope, &step, false)?;
    let Some(pick) = scope.random_picks.remove(&SOUGHT) else {
        return Err(refuse(lowering, "seek without a drawn set"));
    };
    let owner = lowering.field("actor", |lowering| {
        players::lower_single_player(lowering, scope, actor)
    })?;
    // The move reports its arrivals, so a later "that card" names the card
    // in the hand (rule 400.7).
    let hand = movement::resolve_region(scope, RegionKind::Hand, Some(owner));
    let controller = scope.controller();
    let Some((moves, arrivals)) = scope
        .emitter
        .move_arrivals(pick.objects, hand, controller, None)
    else {
        return Err(refuse(lowering, "arrivals of a sought card"));
    };
    for operation in moves {
        scope.emitter.push(operation);
    }
    if pick.maximum == 1
        && scope.emitter.depth() == 0
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
    {
        scope
            .moved_objects
            .insert(result, (arrivals, RegionKind::Hand));
    }
    Ok(())
}

/// The drawn objects that `objects` names.
pub(super) fn drawn(scope: &Scope, objects: &ir::ObjectSet) -> Option<Pick> {
    let ir::ObjectSet::Prepared(binding) = objects else {
        return None;
    };
    scope.random_picks.get(&binding.0).copied()
}
