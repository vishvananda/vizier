use std::collections::BTreeMap;

use vizier_content_magic::{DefinitionCatalog, PermanentSetCondition};
use vizier_core::ObjectId;

use super::{CharacteristicError, CharacteristicRules, CurrentCharacteristics, MagicState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Reference,
    Cached,
    Checked,
}

/// A query owns its scratch results and borrows one immutable semantic input.
/// No cache can outlive this borrow or enter a snapshot, clone, or event.
pub struct CharacteristicQuery<'a> {
    pub(super) state: &'a MagicState,
    pub(super) catalog: &'a DefinitionCatalog,
    pub(super) rules: &'a CharacteristicRules,
    conditions: BTreeMap<ObjectId, Vec<(PermanentSetCondition, bool)>>,
    mode: Mode,
    /// Set while this query derives what an object lends to a borrower: what
    /// that object borrows itself is left out.
    pub(super) lending: bool,
}

impl<'a> CharacteristicQuery<'a> {
    pub const fn catalog(&self) -> &'a DefinitionCatalog {
        self.catalog
    }

    pub fn cached(
        state: &'a MagicState,
        catalog: &'a DefinitionCatalog,
        rules: &'a CharacteristicRules,
        checked: bool,
    ) -> Self {
        Self {
            state,
            catalog,
            rules,
            conditions: BTreeMap::new(),
            mode: if checked { Mode::Checked } else { Mode::Cached },
            lending: false,
        }
    }

    pub fn reference(
        state: &'a MagicState,
        catalog: &'a DefinitionCatalog,
        rules: &'a CharacteristicRules,
    ) -> Self {
        Self {
            mode: Mode::Reference,
            ..Self::cached(state, catalog, rules, false)
        }
    }

    pub fn derive(
        &mut self,
        object: ObjectId,
    ) -> Result<CurrentCharacteristics, CharacteristicError> {
        super::derive_in_query(self, object)
    }

    /// As [`Self::derive`], shared with the memo rather than copied.
    pub fn derive_shared(
        &mut self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        super::derive_in_query_shared(self, object)
    }

    /// The characteristics `object` keeps past this turn, sharing the memo
    /// entry when no turn-scoped continuous effect is active.
    pub fn derive_settled(
        &mut self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        super::derive_settled_shared(self, object)
    }

    /// Alias kept for internal search callers.
    pub fn derive_settled_shared(
        &mut self,
        object: ObjectId,
    ) -> Result<std::sync::Arc<CurrentCharacteristics>, CharacteristicError> {
        super::derive_settled_shared(self, object)
    }

    pub fn condition_holds(
        &mut self,
        source: ObjectId,
        condition: &PermanentSetCondition,
    ) -> Result<bool, CharacteristicError> {
        #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
        crate::state::profile::record_permanent_condition_query();
        let cached = self.conditions.get(&source).and_then(|results| {
            results
                .iter()
                .find_map(|(key, value)| (key == condition).then_some(*value))
        });
        if let Some(value) = cached {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            crate::state::profile::record_permanent_condition_cache_hit();
            if self.mode == Mode::Checked {
                #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
                crate::state::profile::record_permanent_condition_reference_check();
                if value != self.evaluate(source, condition)? {
                    return Err(CharacteristicError::ConditionCacheMismatch);
                }
            }
            return Ok(value);
        }
        let value = self.evaluate(source, condition)?;
        if self.mode != Mode::Reference {
            #[cfg(any(test, feature = "runtime-profiling", feature = "test-support"))]
            crate::state::profile::record_permanent_condition_cache_miss();
            self.conditions
                .entry(source)
                .or_default()
                .push((condition.clone(), value));
        }
        Ok(value)
    }

    pub fn matched_permanent_group(
        &self,
        source: ObjectId,
        predicate: &vizier_content_magic::PermanentSetPredicate,
    ) -> Result<Vec<ObjectId>, CharacteristicError> {
        super::permanent_condition::matched_permanent_group(
            self.state,
            self.catalog,
            self.rules,
            source,
            predicate,
        )
    }

    fn evaluate(
        &self,
        source: ObjectId,
        condition: &PermanentSetCondition,
    ) -> Result<bool, CharacteristicError> {
        super::permanent_condition::evaluate_condition(
            self.state,
            self.catalog,
            self.rules,
            source,
            condition,
        )
    }

    #[cfg(all(any(test, feature = "test-support"), feature = "performance-harness"))]
    pub fn corrupt_condition_for_test(&mut self) {
        let (_, value) = self
            .conditions
            .values_mut()
            .next()
            .expect("cached source")
            .first_mut()
            .expect("cached condition");
        *value = !*value;
    }
}
