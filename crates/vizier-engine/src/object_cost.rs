//! Consuming-object cost groups over game-owned eligibility and payment effects.
use std::collections::BTreeSet;

/// Resolve selected identities, check eligibility and prepare payment effects.
/// The game may queue effects or apply them to a disposable transaction. The
/// enclosing action owns rollback if any later selection or payment fails.
pub trait ObjectCostRules {
    type Choice;
    type Object: Ord;
    type Paid;
    type Error;

    /// Resolve a choice to its current object identity.
    /// # Errors
    /// Returns the game's refusal for stale or unsupported references.
    fn resolve(&self, choice: &Self::Choice) -> Result<Self::Object, Self::Error>;
    /// Check this object's eligibility immediately before payment.
    /// # Errors
    /// Returns the game's refusal if it cannot pay this cost.
    fn eligible(&self, object: &Self::Object) -> Result<(), Self::Error>;
    fn repeated(&self) -> Self::Error;
    /// Prepare consumption and capture the game's historical paid reference.
    /// # Errors
    /// Returns the game's payment failure. Partial effects require rollback by
    /// the enclosing action; they are not undone by this procedure.
    fn pay(&mut self, object: &Self::Object) -> Result<Self::Paid, Self::Error>;
}

/// Pay one consuming-object group in selection order, using each identity at
/// most once. Return exactly one captured payment per selection on success.
/// Group cardinality and interactions with other costs remain game policy.
///
/// # Errors
/// Returns the first resolution, duplicate, eligibility or payment refusal.
/// Later choices are not visited and no partial paid-reference list is returned.
pub fn execute<R: ObjectCostRules>(
    rules: &mut R,
    choices: &[R::Choice],
) -> Result<Vec<R::Paid>, R::Error> {
    let mut seen = BTreeSet::new();
    let mut paid = Vec::with_capacity(choices.len());
    for choice in choices {
        let object = rules.resolve(choice)?;
        if seen.contains(&object) {
            return Err(rules.repeated());
        }
        rules.eligible(&object)?;
        paid.push(rules.pay(&object)?);
        seen.insert(object);
    }
    Ok(paid)
}

#[cfg(test)]
#[path = "object_cost_tests.rs"]
mod tests;
