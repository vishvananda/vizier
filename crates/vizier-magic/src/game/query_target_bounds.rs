//! The computed bounds of a target's object predicate. The engine reads each
//! one as the target is chosen and again as it checks the target while the
//! ability resolves (rules 601.2c and 608.2b). The candidates of one target
//! group share one reading.
//!
//! Work: one program run for each computed input, and one copy of the
//! predicate.

use std::collections::BTreeMap;

use vizier_content_magic::{
    SelectionPredicateDefinition, StackObjectTarget, TargetPredicate, TargetPredicateInput,
};
use vizier_core::PlayerId;
use vizier_rules::ObjectPredicate;

use super::query::RulesQuery;
use super::query::TargetObservation;
use crate::state::{GameInt, ObjectReference, VariableId};

/// What one computed input reads.
#[derive(Clone, Copy)]
enum Bound {
    Value(i64),
    /// X is not chosen yet, so each candidate can satisfy the comparison for
    /// some X (rule 601.2b).
    Open,
    /// No program gave the number.
    Unreadable,
}

/// `predicate` with each computed bound read, or none when it states none.
pub(super) fn read(
    engine: RulesQuery<'_>,
    predicate: &TargetPredicate,
    controller: PlayerId,
    source: &ObjectReference,
    variables: Option<&BTreeMap<VariableId, GameInt>>,
    observation: TargetObservation,
) -> Option<TargetPredicate> {
    let inputs = if let TargetPredicate::ObjectMatching { inputs, .. }
    | TargetPredicate::KindsMatching { inputs, .. } = predicate
    {
        inputs
    } else if let TargetPredicate::StackObject(StackObjectTarget {
        matching: Some(matching),
        ..
    }) = predicate
    {
        &matching.inputs
    } else {
        return None;
    };
    if !inputs.iter().any(computed) {
        return None;
    }
    let bounds = inputs
        .iter()
        .map(|input| match input {
            TargetPredicateInput::ChosenX => Some(
                variables
                    .and_then(|variables| variables.get(&VariableId(0)))
                    .map_or(Bound::Open, |x| Bound::Value(x.get())),
            ),
            TargetPredicateInput::Counted { program, register } => Some(
                super::condition_program::count(engine, *program, *register, source, controller)
                    .map_or(Bound::Unreadable, Bound::Value),
            ),
            TargetPredicateInput::EventAmount => Some(
                observation
                    .event_amount()
                    .map_or(Bound::Unreadable, Bound::Value),
            ),
            TargetPredicateInput::EventObject(number) => Some(
                observation
                    .event_object()
                    .as_ref()
                    .and_then(|object| super::evaluator::object_number(&engine, object, *number))
                    .map_or(Bound::Unreadable, Bound::Value),
            ),
            TargetPredicateInput::Source
            | TargetPredicateInput::Controller
            | TargetPredicateInput::SourceSuccessor
            | TargetPredicateInput::EventSuccessor
            | TargetPredicateInput::DefendingPlayer
            | TargetPredicateInput::ActivePlayer
            | TargetPredicateInput::EventPlayer
            | TargetPredicateInput::SourceTimesKicked
            | TargetPredicateInput::ControllerGraveyardSize
            | TargetPredicateInput::ScaledX { .. }
            | TargetPredicateInput::Subtype(_) => None,
        })
        .collect::<Vec<_>>();
    // No atom reads a computed input after this; its place keeps the
    // positions of the others.
    let inputs = inputs
        .iter()
        .map(|input| {
            if computed(input) {
                TargetPredicateInput::Controller
            } else {
                input.clone()
            }
        })
        .collect();
    if let TargetPredicate::KindsMatching { kinds, .. } = predicate {
        return Some(TargetPredicate::KindsMatching {
            kinds: kinds
                .iter()
                .map(|(domain, predicate)| (*domain, bounded(predicate, &bounds)))
                .collect(),
            inputs,
        });
    }
    if let TargetPredicate::StackObject(filter) = predicate {
        let matching = filter.matching.as_ref()?;
        let mut filter = filter.clone();
        filter.matching = Some(SelectionPredicateDefinition {
            predicate: bounded(&matching.predicate, &bounds),
            inputs,
        });
        return Some(TargetPredicate::StackObject(filter));
    }
    let TargetPredicate::ObjectMatching {
        domain, predicate, ..
    } = predicate
    else {
        return None;
    };
    Some(TargetPredicate::ObjectMatching {
        domain: *domain,
        predicate: bounded(predicate, &bounds),
        inputs,
    })
}

/// The card predicate of a cost with the announced X stated. Before X is
/// chosen each card can satisfy the comparison for some X (rule 601.2b).
pub(super) fn selection(
    matching: &SelectionPredicateDefinition,
    variables: &BTreeMap<VariableId, GameInt>,
) -> Option<SelectionPredicateDefinition> {
    if !matching.inputs.contains(&TargetPredicateInput::ChosenX) {
        return None;
    }
    let x = variables
        .get(&VariableId(0))
        .map_or(Bound::Open, |x| Bound::Value(x.get()));
    let bounds = matching
        .inputs
        .iter()
        .map(|input| (*input == TargetPredicateInput::ChosenX).then_some(x))
        .collect::<Vec<_>>();
    Some(SelectionPredicateDefinition {
        predicate: bounded(&matching.predicate, &bounds),
        inputs: matching
            .inputs
            .iter()
            .map(|input| {
                if *input == TargetPredicateInput::ChosenX {
                    TargetPredicateInput::Controller
                } else {
                    input.clone()
                }
            })
            .collect(),
    })
}

fn computed(input: &TargetPredicateInput) -> bool {
    match input {
        TargetPredicateInput::ChosenX
        | TargetPredicateInput::Counted { .. }
        | TargetPredicateInput::EventObject(_)
        | TargetPredicateInput::EventAmount => true,
        TargetPredicateInput::Source
        | TargetPredicateInput::Controller
        | TargetPredicateInput::SourceSuccessor
        | TargetPredicateInput::EventSuccessor
        | TargetPredicateInput::DefendingPlayer
        | TargetPredicateInput::ActivePlayer
        | TargetPredicateInput::EventPlayer
        | TargetPredicateInput::SourceTimesKicked
        | TargetPredicateInput::ControllerGraveyardSize
        | TargetPredicateInput::ScaledX { .. }
        | TargetPredicateInput::Subtype(_) => false,
    }
}

/// The predicate whose atoms state the numbers that they compare with.
fn bounded(predicate: &ObjectPredicate, bounds: &[Option<Bound>]) -> ObjectPredicate {
    let member = |member: &ObjectPredicate| Box::new(bounded(member, bounds));
    if let ObjectPredicate::CompareInput {
        number,
        comparison,
        input,
    } = predicate
        && let Some(Some(bound)) = bounds.get(usize::from(*input))
    {
        return match bound {
            Bound::Value(value) => ObjectPredicate::Compare {
                number: *number,
                comparison: *comparison,
                value: *value,
            },
            Bound::Open => ObjectPredicate::All(Vec::new()),
            Bound::Unreadable => ObjectPredicate::Any(Vec::new()),
        };
    }
    if let ObjectPredicate::All(members) = predicate {
        return ObjectPredicate::All(members.iter().map(|m| bounded(m, bounds)).collect());
    }
    if let ObjectPredicate::Any(members) = predicate {
        return ObjectPredicate::Any(members.iter().map(|m| bounded(m, bounds)).collect());
    }
    if let ObjectPredicate::Not(inner) = predicate {
        return ObjectPredicate::Not(member(inner));
    }
    if let ObjectPredicate::AttachedTo(inner) = predicate {
        return ObjectPredicate::AttachedTo(member(inner));
    }
    if let ObjectPredicate::HasAttached(inner) = predicate {
        return ObjectPredicate::HasAttached(member(inner));
    }
    if let ObjectPredicate::PairedWith(inner) = predicate {
        return ObjectPredicate::PairedWith(member(inner));
    }
    if let ObjectPredicate::InBlockWith {
        role,
        member: inner,
    } = predicate
    {
        return ObjectPredicate::InBlockWith {
            role: *role,
            member: member(inner),
        };
    }
    if let ObjectPredicate::ActedWith { act, role, partner } = predicate {
        return ObjectPredicate::ActedWith {
            act: *act,
            role: *role,
            partner: member(partner),
        };
    }
    if let ObjectPredicate::TargetsPermanent(inner) = predicate {
        return ObjectPredicate::TargetsPermanent(member(inner));
    }
    if let ObjectPredicate::AbilityOf(inner) = predicate {
        return ObjectPredicate::AbilityOf(member(inner));
    }
    predicate.clone()
}
