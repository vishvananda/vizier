//! Owner of the objects that a payment of this resolution took (rules 118.12,
//! 400.7 and 608.2h). `CostObjects` of such a payment names them by the
//! payment and the part of its cost. `Before` is each object as it was paid,
//! as it last existed. `After` is the new object of each that moved. The
//! payment records a part only when its consequence names it, so another
//! program does not change. A count, a number, a filter, a characteristic and
//! an action read the same record.
//!
//! Work: one walk of the consequence, one load for each recorded part and one
//! pass over its objects for each filtered read. No read scans a zone.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{move_results, objects};

/// What a filter can read on the members.
#[derive(Debug, Clone, Copy)]
pub(super) enum Facts {
    /// Departed permanents and permanents, by what they last were.
    LastKnown,
    /// Cards in a public zone outside the battlefield.
    Cards,
    /// Only their number is known.
    Number,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Side {
    pub(super) set: Register,
    pub(super) facts: Facts,
}

/// The members of one phase, or the engine part that is missing for them.
pub(super) type Known = Result<Side, &'static str>;

/// The record of one part of one payment.
#[derive(Debug, Clone, Copy)]
pub(super) struct Paid {
    pub(super) before: Known,
    pub(super) after: Known,
    /// The part names one object, so "that creature" has one meaning.
    pub(super) one: bool,
    /// The new objects are face up in exile.
    pub(super) exiled: bool,
    /// The new objects are permanents: the payment put them onto the
    /// battlefield.
    pub(super) entered: bool,
}

/// Whether `cards` names what a payment of this program put onto the
/// battlefield.
pub(super) fn entered(scope: &Scope, cards: &ir::ObjectSet) -> bool {
    performed(scope, cards).is_some_and(|(_, paid)| paid.entered)
}

/// The one recorded part whose arrivals `cards` names, and its payment. "That
/// card" names them only when the part moves one object.
fn performed<'a>(scope: &'a Scope, cards: &ir::ObjectSet) -> Option<(u32, &'a Paid)> {
    let (set, alone) = if let ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 }) = cards
    {
        (objects.as_ref(), true)
    } else {
        (cards, false)
    };
    let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(result),
        component,
        view: ir::CostObjectView::Performed,
        phase: ir::ObjectPhase::After,
    } = set
    else {
        return None;
    };
    let [part] = component.as_slice() else {
        return None;
    };
    let paid = scope.paid.get(&(result.0, *part))?;
    (paid.one || !alone).then_some((result.0, paid))
}

/// The cards that a payment of this program put into exile, named as they
/// are there (rule 400.7j): the payment and their set.
pub(super) fn exiled(scope: &Scope, cards: &ir::ObjectSet) -> Option<(u32, Register)> {
    let (result, paid) = performed(scope, cards)?;
    let members = paid.after.ok()?;
    paid.exiled.then_some((result, members.set))
}

/// Whether the program names the objects of this payment.
pub(super) fn named_by(program: &ir::Program, payment: u32) -> bool {
    let mut reads = Reads {
        payment,
        found: false,
    };
    program.walk(&mut reads);
    reads.found
}

/// Whether resolving this consequence needs the objects or the receipt of the payment.
pub(super) fn uses_receipt(program: &ir::Program, payment: u32) -> bool {
    named_by(program, payment) || recorded_by(program, payment)
}

/// Whether a consequence names the payment itself as one recorded object.
pub(super) fn recorded_by(program: &ir::Program, payment: u32) -> bool {
    let mut reads = RecordedReads {
        payment,
        found: false,
    };
    program.walk(&mut reads);
    reads.found
}

struct RecordedReads {
    payment: u32,
    found: bool,
}

impl Visitor for RecordedReads {
    fn object_ref(&mut self, object: &ir::ObjectRef) -> bool {
        if let ir::ObjectRef::Recorded { result, by: None } = object {
            self.found |= result.0 == self.payment;
        }
        !self.found
    }
}

struct Reads {
    payment: u32,
    found: bool,
}

impl Visitor for Reads {
    fn object_set(&mut self, set: &ir::ObjectSet) -> bool {
        if let ir::ObjectSet::CostObjects {
            payment: ir::PaymentRef::Resolution(result),
            ..
        } = set
        {
            self.found |= result.0 == self.payment;
        }
        !self.found
    }
}

/// The recorded members that `set` names. `None` is another set, or a part
/// that no payment of this program recorded.
fn side(scope: &Scope, set: &ir::ObjectSet) -> Option<(Known, bool)> {
    let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(result),
        component,
        view,
        phase,
    } = set
    else {
        return None;
    };
    let [part] = component.as_slice() else {
        return None;
    };
    let paid = scope.paid.get(&(result.0, *part))?;
    let known = match (phase, view) {
        (ir::ObjectPhase::Before, _) => paid.before,
        (ir::ObjectPhase::After, ir::CostObjectView::Performed) => paid.after,
        // The inputs of a payment are the objects before it.
        (ir::ObjectPhase::After, ir::CostObjectView::Inputs) => Err("new objects of paid inputs"),
    };
    Some((known, paid.one))
}

fn found(lowering: &mut Lowering, set: &ir::ObjectSet, known: Known) -> Lowered<Side> {
    known.map_err(|gap| lowering.refuse("ObjectSet", set, NodeCapability::Engine(gap)))
}

/// The recorded members, filtered when the set says so. `counted` says that
/// the reader takes only their number. `None` is another set.
pub(super) fn members(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
    counted: bool,
) -> Option<Lowered<Register>> {
    let (source, filter) = if let ir::ObjectSet::Matching { objects, filter } = set {
        (objects.as_ref(), Some(filter))
    } else {
        (set, None)
    };
    let (known, _) = side(scope, source)?;
    Some(found(lowering, source, known).and_then(|members| {
        let Some(filter) = filter else {
            // A card that left without a result can only be counted.
            if matches!(members.facts, Facts::Number) && !counted {
                return Err(lowering.refuse(
                    "ObjectSet",
                    source,
                    NodeCapability::Engine("result of a paid move of this form"),
                ));
            }
            return Ok(members.set);
        };
        let selected = match members.facts {
            Facts::LastKnown => move_results::retained_filter(lowering, scope, filter)?,
            Facts::Cards => move_results::card_filter(lowering, scope, filter, None)?,
            Facts::Number => {
                return Err(lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Engine("result of a paid move of this form"),
                ));
            }
        };
        objects::select_matching(
            lowering,
            scope,
            members.set,
            MAXIMUM_BOUNDED_ITEMS,
            selected,
        )
    }))
}

/// Read the actual departure of the single recorded move payment. A selected
/// candidate or an unreported move is not a receipt of a departure.
pub(super) fn recorded_one(
    lowering: &mut Lowering,
    scope: &Scope,
    object: &ir::ObjectRef,
    result: u32,
) -> Lowered<Register> {
    let departure = scope.paid.get(&(result, 0)).filter(|paid| paid.one);
    match departure.map(|paid| paid.before) {
        Some(Ok(Side {
            set,
            facts: Facts::LastKnown,
        })) => Ok(set),
        Some(
            Ok(Side {
                facts: Facts::Cards | Facts::Number,
                ..
            })
            | Err(_),
        )
        | None => Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("departure receipt of the recorded payment"),
        )),
    }
}

/// The objects that an instruction acts on. A departed permanent is not
/// found again (rule 400.7), so only a set that still has them is admitted.
pub(super) fn acted(
    lowering: &mut Lowering,
    scope: &Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Register>> {
    let (known, _) = side(scope, set)?;
    let known = if matches!(
        set,
        ir::ObjectSet::CostObjects {
            phase: ir::ObjectPhase::Before,
            ..
        }
    ) {
        Err("action on a paid object as it was")
    } else {
        known
    };
    Some(found(lowering, set, known).map(|members| members.set))
}

/// The one card that a payment discarded. The set is empty if the card went
/// unseen to a hidden zone (rule 701.9c). `None` is another reference.
pub(super) fn discarded_card(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return None;
    };
    let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(result),
        component,
        phase: ir::ObjectPhase::Before,
        view: ir::CostObjectView::Inputs | ir::CostObjectView::Performed,
    } = objects.as_ref()
    else {
        return None;
    };
    let [part] = component.as_slice() else {
        return None;
    };
    let paid = scope.paid.get(&(result.0, *part))?;
    paid.before
        .ok()
        .filter(|members| paid.one && !paid.exiled && matches!(members.facts, Facts::Cards))
        .map(|members| members.set)
}

/// "That creature": the one object of a part, as a set that is empty when the
/// payment took nothing. `None` is another reference.
pub(super) fn one(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return None;
    };
    let (known, one) = side(scope, objects)?;
    known
        .ok()
        .filter(|members| one && !matches!(members.facts, Facts::Number))
        .map(|members| members.set)
}
