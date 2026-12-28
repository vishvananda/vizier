//! The shared quality atom: whether a candidate has a value in common with
//! another object, or with the objects of a set (rules 105.2, 201.2a and 205).
//!
//! Work: each set is read once, with one quality read for each member. Each
//! candidate then costs one quality read and one lookup for each value.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_rules::{ObjectPredicate, SharedQuality, SharedWith};

use super::{EvaluationError, PredicateInput, QualityValue, RuntimeQueries};
use crate::state::ObjectReference;

/// The members of a set that have one value: how many, and the first of them.
#[derive(Debug)]
pub(super) struct Holders {
    count: usize,
    first: ObjectReference,
}

/// The values that a set offers to a candidate.
pub(super) type SetValues = BTreeMap<QualityValue, Holders>;

/// The values of each set atom of one predicate, by the atom's operands.
pub(super) type OfSets = BTreeMap<(SharedQuality, SharedWith, u16), SetValues>;

/// Reads the sets that the predicate compares with, once.
pub(super) fn of_sets(
    queries: &dyn RuntimeQueries,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
) -> Result<OfSets, EvaluationError> {
    let mut atoms = BTreeSet::new();
    predicate.visit(&mut |atom| {
        if let ObjectPredicate::Shares {
            quality,
            with,
            input,
        } = atom
            && *with != SharedWith::Object
        {
            atoms.insert((*quality, *with, *input));
        }
    });
    let mut sets = OfSets::new();
    for (quality, with, input) in atoms {
        let Some(PredicateInput::Objects(objects)) = inputs.get(usize::from(input)) else {
            return Err(EvaluationError::MissingPredicateQuery);
        };
        sets.insert(
            (quality, with, input),
            read(queries, objects, quality, with)?,
        );
    }
    Ok(sets)
}

fn values_of(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    quality: SharedQuality,
) -> Result<BTreeSet<QualityValue>, EvaluationError> {
    queries
        .object_shared_values(object, quality)
        .map(|values| values.into_iter().collect())
        .ok_or(EvaluationError::MissingPredicateQuery)
}

fn read(
    queries: &dyn RuntimeQueries,
    objects: &[ObjectReference],
    quality: SharedQuality,
    with: SharedWith,
) -> Result<SetValues, EvaluationError> {
    let mut values = SetValues::new();
    for object in objects {
        for value in values_of(queries, object, quality)? {
            values
                .entry(value)
                .or_insert_with(|| Holders {
                    count: 0,
                    first: object.clone(),
                })
                .count += 1;
        }
    }
    if with == SharedWith::MostCommonOf {
        // Values that tie for the most objects all qualify.
        let most = values.values().map(|holders| holders.count).max();
        values.retain(|_, holders| Some(holders.count) == most);
    }
    Ok(values)
}

/// Whether `object` shares a value with what `input` holds. `read_set` is the
/// set of the atom when a selection has read it already.
pub(super) fn holds(
    queries: &dyn RuntimeQueries,
    object: &ObjectReference,
    (quality, with): (SharedQuality, SharedWith),
    input: PredicateInput<'_>,
    read_set: Option<&SetValues>,
) -> Result<bool, EvaluationError> {
    let own = values_of(queries, object, quality)?;
    if with == SharedWith::Object {
        let PredicateInput::Object(other) = input else {
            return Err(EvaluationError::MissingPredicateQuery);
        };
        return Ok(!own.is_disjoint(&values_of(queries, other, quality)?));
    }
    let PredicateInput::Objects(objects) = input else {
        return Err(EvaluationError::MissingPredicateQuery);
    };
    let owned;
    let set = if let Some(set) = read_set {
        set
    } else {
        owned = read(queries, objects, quality, with)?;
        &owned
    };
    Ok(own.iter().any(|value| {
        set.get(value).is_some_and(|holders| {
            with != SharedWith::AnotherOf || holders.count > 1 || holders.first != *object
        })
    }))
}
