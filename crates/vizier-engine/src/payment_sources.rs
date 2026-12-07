//! Execute selected producers in order against a resource pool.
//!
//! Games own availability, activation costs, production effects and provenance.
//! This procedure updates a prospective pool after each paid activation; it is
//! not a transaction. Callers must discard partial effects and the pool when
//! their enclosing action fails.
use std::collections::BTreeSet;

pub trait SourceRules {
    type Source: Ord;
    type Selection;
    type Unit;
    type Error;

    fn source(&self, selection: &Self::Selection) -> Self::Source;
    fn duplicate(&self) -> Self::Error;
    /// Check this selection against the game's available producers.
    ///
    /// # Errors
    /// Returns the game's refusal when the selection is unavailable or invalid.
    fn validate(&self, selection: &Self::Selection) -> Result<(), Self::Error>;
    /// Return the pool after paying this producer's resource activation cost.
    ///
    /// # Errors
    /// Returns the game's refusal if the activation cannot be paid.
    fn pay_activation(
        &self,
        selection: &Self::Selection,
        pool: &[Self::Unit],
    ) -> Result<Vec<Self::Unit>, Self::Error>;
    /// Apply production effects and return output units in game order.
    ///
    /// # Errors
    /// Returns the game's refusal if production cannot complete. Any effects
    /// already applied belong to the enclosing action's rollback boundary.
    fn produce(&mut self, selection: &Self::Selection) -> Result<Vec<Self::Unit>, Self::Error>;
}

/// Validate each source once, pay its activation before producing its output,
/// then append that output in game order. Earlier output may fund later sources.
/// A failed production leaves the activation's payment in the prospective pool;
/// neither that pool nor the game's partial effects may be committed on failure.
///
/// # Errors
/// Returns the game's duplicate-source refusal or the first validation,
/// activation-payment or production error; later selections are not visited.
pub fn execute<R: SourceRules>(
    rules: &mut R,
    selections: &[R::Selection],
    pool: &mut Vec<R::Unit>,
) -> Result<(), R::Error> {
    let mut seen = BTreeSet::new();
    for selection in selections {
        if !seen.insert(rules.source(selection)) {
            return Err(rules.duplicate());
        }
        rules.validate(selection)?;
        *pool = rules.pay_activation(selection, pool)?;
        pool.extend(rules.produce(selection)?);
    }
    Ok(())
}

#[cfg(test)]
#[path = "payment_source_tests.rs"]
mod tests;
