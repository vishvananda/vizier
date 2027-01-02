//! "That was put there from the battlefield this turn", "that attacked this
//! turn": what happened to the candidate. A history lowers only when a fact
//! that the engine records for the object answers it. Each other one names
//! the record that the engine lacks.
//!
//! Work: constant.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ObjectPredicate, ObjectStateFact, PairAct, PairRole};

use super::{Input, Inputs};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::event_subject::ObservedPermanent;

/// "That was put there from the battlefield this turn". A card in a
/// graveyard is a new object from the move that put it there, so the record
/// of that move names it (rule 400.7).
pub(super) fn arrival(
    lowering: &mut Lowering,
    inputs: &Inputs,
    filter: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
) -> Lowered<ObjectPredicate> {
    use ir::EventZone as Z;
    let fact = if inputs.reads.arrivals {
        match from {
            None => Ok(ObjectStateFact::PutIntoGraveyardThisTurn),
            Some(Z::Battlefield) => Ok(ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn),
            Some(Z::Library) => Ok(ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn),
            Some(
                Z::Graveyard
                | Z::Hand
                | Z::Exile
                | Z::Stack
                | Z::Command
                | Z::Ante
                | Z::Outside
                | Z::PlanarDeck,
            ) => Err("origin zone of a graveyard arrival"),
        }
    } else {
        Err("arrival outside a graveyard selection")
    };
    fact.map(ObjectPredicate::State)
        .map_err(|gap| lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

pub(super) fn history(
    lowering: &mut Lowering,
    scope: &mut Scope,
    inputs: &mut Inputs,
    filter: &ir::ObjectFilter,
    (event, window): (&ir::ObjectHistory, &ir::ObjectWindow),
) -> Lowered<ObjectPredicate> {
    // Rule 702.51: the creatures that convoked this spell, or the spell that
    // this permanent was. It happens once, so the window adds nothing.
    if let ir::ObjectHistory::Convoked(object) = event
        && matches!(
            window,
            ir::ObjectWindow::ThisGame | ir::ObjectWindow::ThisTurn
        )
        && inputs.reads.source
        && is_source(scope, object)
    {
        // A resolving spell is its own source.
        let source = scope
            .spell_source_count()
            .map_or(Input::Source, Input::Register);
        return Ok(ObjectPredicate::ConvokedSource(inputs.index(source)));
    }
    // Rule 509.1: a creature that blocked, or that had a blocker.
    if matches!(window, ir::ObjectWindow::ThisTurn)
        && let ir::ObjectHistory::Blocked | ir::ObjectHistory::WasBlocked = event
    {
        let role = if matches!(event, ir::ObjectHistory::Blocked) {
            PairRole::Actor
        } else {
            PairRole::Object
        };
        return Ok(blocked(role));
    }
    let fact = match window {
        ir::ObjectWindow::ThisTurn => fact(inputs.reads.arrivals, event),
        ir::ObjectWindow::ThisCombat | ir::ObjectWindow::ThisGame => {
            Err("history of a combat or of the game")
        }
        ir::ObjectWindow::LastTurnOf(..)
        | ir::ObjectWindow::SinceLastUpkeepOf(..)
        | ir::ObjectWindow::SinceLastTurnOf(..)
        | ir::ObjectWindow::LastCombatOf(..)
        | ir::ObjectWindow::TurnOf(..) => Err("history of another turn or since one"),
    };
    fact.map(ObjectPredicate::State)
        .map_err(|gap| lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

/// Whether `object` is the source: by name, or as "it" where every event of
/// the trigger happens to the source.
fn is_source(scope: &Scope, object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::Source)
        || (matches!(object, ir::ObjectRef::EventSubject)
            && scope.event_is_source
            && scope.event_subject.is_none()
            && scope
                .observed_permanent
                .is_none_or(|observed| observed == ObservedPermanent::Other))
}

/// The fact that states `event` of this turn. `arrivals` says that the
/// candidates are graveyard cards, each a new object from the move that put
/// it there (rule 400.7).
fn fact(arrivals: bool, event: &ir::ObjectHistory) -> Result<ObjectStateFact, &'static str> {
    use ir::ObjectHistory as H;
    let graveyard = |fact| {
        if arrivals {
            Ok(fact)
        } else {
            Err("arrival outside a graveyard selection")
        }
    };
    match event {
        H::Attacked => Ok(ObjectStateFact::AttackedThisTurn),
        H::Entered => Ok(ObjectStateFact::EnteredThisTurn),
        H::PutIntoGraveyard => graveyard(ObjectStateFact::PutIntoGraveyardThisTurn),
        // "Put there from the battlefield".
        H::DiedOrPutFromBattlefield => {
            graveyard(ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn)
        }
        H::AttackedDefender(..) => Err("defender of a past attack"),
        H::Blocked | H::WasBlocked => Err("block record of a creature"),
        H::Regenerated => Err("regeneration record"),
        H::AbilityActivated => Err("activation record of an object"),
        H::Drawn(..) => Err("draw record of a card"),
        // A card that was cycled was discarded (rule 702.29a).
        H::CycledOrDiscarded | H::Discarded => graveyard(ObjectStateFact::DiscardedThisTurn),
        H::Cycled => Err("cycling record of a card"),
        // The engine records a mill wherever it put the card (rule 701.17c),
        // so the zone of the candidate does not matter.
        H::Milled => Ok(ObjectStateFact::MilledThisTurn),
        H::Surveilled => Err("surveil record of a card"),
        H::Sacrificed => Err("sacrifice record of a card"),
        H::Exiled | H::ExiledFromGraveyard(..) => Err("exile arrival of a card"),
        H::PutIntoHand => Err("hand arrival of a card"),
        H::DealtCombatDamage => Err("combat damage record of an object"),
        H::DamagedBy(..) => Err("damage record with its source"),
        H::Enlisted(..) | H::Convoked(..) | H::Exploited(..) | H::TappedToPayFor(..) => {
            Err("record of the objects that paid for another")
        }
        H::CountersPutBy { .. } | H::CountersPutWith { .. } | H::CountersRemovedWith { .. } => {
            Err("counter record of an object")
        }
        H::PhasedOutWith(..) => Err("phasing record"),
    }
}

/// The candidate took this side of a block this turn.
pub(super) fn blocked(role: PairRole) -> ObjectPredicate {
    ObjectPredicate::ActedWith {
        act: PairAct::Blocks,
        role,
        partner: Box::new(super::attacks::any_creature()),
    }
}

/// "Attacked this combat", "was blocked by it this combat": the record of the
/// present combat that states this of the candidate.
pub(super) fn combat_record(event: &ir::EventSpec) -> Result<super::Record<'_>, &'static str> {
    use ir::{EventSpec as E, ObjectEvent as O, ObjectFilter as F, ObjectRef as R};
    let gap = "history of a combat or of the game";
    if matches!(
        event,
        E::Object {
            event: O::Attacks,
            objects: F::SameObject(R::Candidate),
        }
    ) {
        let act = PairAct::AttacksThisCombat;
        return Ok(super::acted(act, PairRole::Actor, None));
    }
    let E::Pair {
        event: pair @ (ir::PairEvent::Blocks | ir::PairEvent::BecomesBlockedBy),
        objects,
        others,
    } = event
    else {
        return Err(gap);
    };
    let super::Record::Acted(mut acts) = super::pair_record(*pair, objects, others)? else {
        return Err(gap);
    };
    for act in &mut acts {
        act.kind = PairAct::BlocksThisCombat;
    }
    Ok(super::Record::Acted(acts))
}

/// "If it was blocked this turn": a test of one object. The reading states
/// the event "becomes blocked" (rule 509.1h). A set of objects "that blocked
/// this turn" gets the same event in the reading, so only the test of one
/// object is read here. The history has the blockers of an attacker: a block
/// that an effect states without a blocker is not in it.
pub(in crate::oracle_node) fn became_blocked(filter: &ir::ObjectFilter) -> Option<ObjectPredicate> {
    let ir::ObjectFilter::Condition(stated) = filter else {
        return None;
    };
    let ir::EventSpec::Object {
        event: ir::ObjectEvent::BecomesBlocked,
        objects,
    } = crate::oracle_node::turn_history::history_at_least_one(stated)?
    else {
        return None;
    };
    matches!(
        objects,
        ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate)
    )
    .then(|| blocked(PairRole::Object))
}

/// "Creatures that blocked or were blocked this turn": the mark of a blocker
/// beside the event of an attacker. The event alone can be a reading of "that
/// blocked this turn", so only the two together name both sides.
pub(super) fn blocked_either_side(filters: &[ir::ObjectFilter]) -> Option<ObjectPredicate> {
    let [first, second] = filters else {
        return None;
    };
    let mark = ir::ObjectFilter::State(ir::ObjectState::BlockedThisTurn);
    let history = if crate::oracle_node::context::same_ir(first, &mark) {
        second
    } else if crate::oracle_node::context::same_ir(second, &mark) {
        first
    } else {
        return None;
    };
    let attacker = became_blocked(history)?;
    Some(ObjectPredicate::Any(vec![
        blocked(PairRole::Actor),
        attacker,
    ]))
}
