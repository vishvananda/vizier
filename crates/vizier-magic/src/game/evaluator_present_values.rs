//! Tests that compare a candidate with the objects that are present: a shared
//! quality (rules 105.2, 201.2a and 205) and the greatest or smallest number
//! (rule 608.2h).
//!
//! Work: each test reads each object of the set at most once. A selection
//! over N candidates and a set of M objects costs N times M.

use std::hash::{DefaultHasher, Hash, Hasher};

use vizier_rules::{ObjectNumber, ObjectPredicate, PresentSet, SharedQuality, SharedWith};

use super::{Context, EvaluationError, object_number};
use crate::state::ObjectReference;

impl Context<'_> {
    pub(super) fn shares_with_present(
        &self,
        object: &ObjectReference,
        (quality, with): (SharedQuality, SharedWith),
        set: PresentSet,
        member: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let values = self
            .queries
            .object_shared_values(object, quality)
            .ok_or_else(missing)?;
        // An object with no value shares nothing.
        if values.is_empty() {
            return Ok(false);
        }
        let related = self.of_others();
        for other in related.queries.present_objects(set).ok_or_else(missing)? {
            let skipped = match with {
                SharedWith::AnotherOf => related.queries.same_object(object, &other),
                SharedWith::Object | SharedWith::AnyOf | SharedWith::MostCommonOf => false,
            };
            if skipped || !related.holds(&other, member)? {
                continue;
            }
            let others = related
                .queries
                .object_shared_values(&other, quality)
                .ok_or_else(missing)?;
            if others.iter().any(|value| values.contains(value)) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn extreme_among_present(
        &self,
        object: &ObjectReference,
        (number, highest): (ObjectNumber, bool),
        member: &ObjectPredicate,
    ) -> Result<bool, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        if !self.holds(object, member)? || !self.has_number(object, number)? {
            return Ok(false);
        }
        let own = object_number(self.queries, object, number).ok_or_else(missing)?;
        let walk = || self.bound_among_present((number, highest), member);
        // A member that reads an input is a different set for each value of
        // it, which the memo key does not hold.
        let mut reads_inputs = false;
        member.visit(&mut |atom| reads_inputs |= atom.inputs().next().is_some());
        let bound = if reads_inputs {
            walk()?
        } else {
            let mut hasher = DefaultHasher::new();
            (member, number, highest, self.substitutions).hash(&mut hasher);
            self.queries.present_bound(hasher.finish(), &walk)?
        };
        Ok(bound.is_none_or(|bound| if highest { own >= bound } else { own <= bound }))
    }

    /// The greatest or smallest number among the members that are present;
    /// none without a member.
    fn bound_among_present(
        &self,
        (number, highest): (ObjectNumber, bool),
        member: &ObjectPredicate,
    ) -> Result<Option<i64>, EvaluationError> {
        let missing = || EvaluationError::MissingPredicateQuery;
        let related = self.of_others();
        let present = related
            .queries
            .present_objects(PresentSet::Battlefield)
            .ok_or_else(missing)?;
        let mut bound: Option<i64> = None;
        for other in present {
            if !related.holds(&other, member)? || !related.has_number(&other, number)? {
                continue;
            }
            let value = object_number(related.queries, &other, number).ok_or_else(missing)?;
            bound = Some(bound.map_or(value, |bound| {
                if highest {
                    bound.max(value)
                } else {
                    bound.min(value)
                }
            }));
        }
        Ok(bound)
    }

    /// The same test, asked of an object other than the candidate.
    fn of_others(&self) -> Self {
        Self {
            queries: self.queries.related_queries().unwrap_or(self.queries),
            ..*self
        }
    }
}
