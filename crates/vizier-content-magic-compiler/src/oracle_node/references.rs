//! What a frame holds for a reference to an object that an event, an earlier
//! instruction of the resolution or a payment fixed. A recipient, a number, a
//! condition, a filter, a player ("its controller") and a copy all ask here,
//! so one reference has one meaning for each of them.
//!
//! An announced target, the source and an attachment are live objects with
//! their own readers in [`super::object_refs`]. Everything here keeps last
//! known information (rules 608.2h and 603.10a).
//!
//! Work: each reference takes a constant number of operations and no read
//! scans a zone or the history.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};

/// "The chosen card", read from the card's words: the one object of the only
/// choice that this program made so far.
pub(super) fn only_choice(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    if !matches!(
        object,
        ir::ObjectRef::Earlier {
            what: ir::EarlierObjects::Selected,
            by: None,
        }
    ) {
        return None;
    }
    let mut choices = scope.selections.values();
    let &(chosen, maximum) = choices.next()?;
    (choices.next().is_none() && maximum == 1).then_some(chosen)
}

/// "The chosen cards": the cards of the only choice that this program made so
/// far, or else the one card that its only reveal showed.
pub(super) fn chosen_cards(scope: &Scope, objects: &ir::ObjectSet) -> Option<(Register, u16)> {
    let selected = if let ir::ObjectSet::One(object) = objects {
        matches!(
            object,
            ir::ObjectRef::Earlier {
                what: ir::EarlierObjects::Selected,
                by: None,
            }
        )
    } else {
        matches!(
            objects,
            ir::ObjectSet::Earlier {
                what: ir::EarlierObjects::Selected,
                by: None,
            }
        )
    };
    if !selected {
        return None;
    }
    let mut choices = scope.selections.values();
    let Some(&choice) = choices.next() else {
        return super::card_sets::only_revealed(scope).map(|card| (card, 1));
    };
    choices.next().is_none().then_some(choice)
}

/// The register that holds a referenced object.
#[derive(Debug, Clone, Copy)]
pub(super) enum Held {
    /// The object itself.
    Object(Register),
    /// A set of at most one object. It is empty when the choice, the move or
    /// the payment did not happen (rule 609.3).
    Set(Register),
}

impl Held {
    /// The register that a number can read: a set of one gives the sum over
    /// that set.
    pub(super) fn register(self) -> Register {
        match self {
            Self::Object(register) | Self::Set(register) => register,
        }
    }
}

/// What the frame holds for `object`. `None` is a reference that nothing here
/// supplies.
pub(super) fn held(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Lowered<Held>> {
    if let Some(captured) = super::object_refs::scheduled(scope, object) {
        let captured = super::object_refs::object_of(scope, captured);
        return Some(Ok(Held::Object(captured)));
    }
    if let Some(chosen) = only_choice(scope, object) {
        return Some(Ok(Held::Set(chosen)));
    }
    if matches!(
        object,
        ir::ObjectRef::Earlier {
            what: ir::EarlierObjects::Sacrificed,
            by: None,
        }
    ) && let Some(paid) = super::payment_input::sacrificed(scope)
    {
        return Some(Ok(Held::Object(paid)));
    }
    if matches!(
        object,
        ir::ObjectRef::Earlier {
            what: ir::EarlierObjects::Revealed,
            by: None,
        }
    ) && let Some(revealed) = super::card_sets::only_revealed(scope)
    {
        return Some(Ok(Held::Set(revealed)));
    }
    if let ir::ObjectRef::Result {
        result,
        phase,
        index: 0,
    } = object
    {
        let set = match phase {
            ir::ObjectPhase::After => super::result_objects::one(scope, object),
            ir::ObjectPhase::Before => super::receipt::before_one(scope, result.0),
        };
        return set.map(|set| Ok(Held::Set(set)));
    }
    // "That creature" after an instruction that took one object is that
    // object as it last was (rule 608.2h).
    if let ir::ObjectRef::Recorded { result, by: None } = object {
        return super::receipt::before_one(scope, result.0).map(|set| Ok(Held::Set(set)));
    }
    if let ir::ObjectRef::SoleTargetOf(spell) = object {
        return sole_target(scope, spell).map(|set| Ok(Held::Set(set)));
    }
    if let ir::ObjectRef::Query { objects, index: 0 } = object {
        return queried(lowering, scope, object, objects);
    }
    super::object_refs::event_object(scope, object).map(|object| Ok(Held::Object(object)))
}

/// The one object that the spell of this cast trigger targets, as a set that
/// is empty when a new choice of targets named a player (rule 115.7). `None`
/// is another spell.
pub(super) fn sole_target(scope: &mut Scope, spell: &ir::ObjectRef) -> Option<Register> {
    if !super::stack_target::names_cast_spell(scope.subject_role, spell) {
        return None;
    }
    let spell = super::stack_target::observed_spell(scope);
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SpellObjectTarget,
        inputs: vec![spell],
    });
    Some(out)
}

/// "That card": the only member of a set that holds at most one.
fn queried(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    objects: &ir::ObjectSet,
) -> Option<Lowered<Held>> {
    if let Some(set) = super::paid::one(scope, object) {
        return Some(Ok(Held::Set(set)));
    }
    if let Some(cost) = super::payment_input::object(scope, object) {
        return Some(Ok(Held::Object(cost)));
    }
    if let ir::ObjectSet::Transition { result, phase } = objects {
        if matches!(phase, ir::ObjectPhase::Before)
            && let Some(card) = super::receipt::discarded_one(lowering, scope, result.0)
        {
            return Some(card.map(Held::Set));
        }
        let set = match phase {
            ir::ObjectPhase::Before => super::receipt::before_one(scope, result.0),
            ir::ObjectPhase::After => super::result_objects::one(
                scope,
                &ir::ObjectRef::Result {
                    result: result.clone(),
                    phase: phase.clone(),
                    index: 0,
                },
            ),
        };
        return set.map(|set| Ok(Held::Set(set)));
    }
    if let ir::ObjectSet::Selected(result) = objects {
        let (set, maximum) = scope.selections.get(&result.0).copied()?;
        return (maximum == 1 && scope.chosen_results.contains(&result.0))
            .then_some(Ok(Held::Set(set)));
    }
    if let Some(card) =
        super::card_sets::stopped_at(scope, objects).or_else(|| super::scan::one(scope, objects))
    {
        return Some(Ok(Held::Set(card)));
    }
    if let ir::ObjectSet::Observed(result) = objects
        && super::card_sets::holds_one(scope, result.0)
    {
        return super::card_sets::read_one(lowering, scope, objects).map(|set| set.map(Held::Set));
    }
    None
}

/// The referenced object as an object value. A set of one gives its member;
/// the instructions that read an absent member are skipped.
pub(super) fn object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Option<Lowered<Register>> {
    held(lowering, scope, object).map(|held| {
        held.map(|held| match held {
            Held::Object(object) => object,
            Held::Set(set) => sole(scope, set),
        })
    })
}

fn sole(scope: &mut Scope, set: Register) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SoleObject,
        inputs: vec![set],
    });
    out
}
