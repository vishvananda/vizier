//! Source-bound damage records and whole-batch completion.
//!
//! Games retain their recipient vocabulary, riders and state storage. Completion
//! binds sources and collects every recipient before validating and applying the
//! whole batch. No application follows failed binding, collection or validation.

use vizier_core::CheckedI64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageEvent<A, P, R = ()> {
    pub assignments: Vec<A>,
    pub prevention: Vec<P>,
    pub results: Vec<R>,
}

/// A finite pool's recorded consumption. Static prevention need not spend a pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamagePreventionResult<E> {
    pub effect: E,
    pub prevented: CheckedI64,
    pub shield_before: CheckedI64,
    pub shield_after: CheckedI64,
}

impl<E> DamagePreventionResult<E> {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.prevented > CheckedI64::ZERO
            && self.shield_after >= CheckedI64::ZERO
            && self.shield_before.checked_sub(self.shield_after).ok() == Some(self.prevented)
    }
}

/// Access to an existing game record without changing its serialized layout.
pub trait Assignment {
    type Source;
    type Recipient;
    fn source(&self) -> &Self::Source;
    fn recipients(&self) -> &[Self::Recipient];
}

/// Owned assignment for games without a pre-existing source/recipient layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceAssignment<S, R> {
    pub source: S,
    pub recipients: Vec<R>,
}

impl<S, R> Assignment for SourceAssignment<S, R> {
    type Source = S;
    type Recipient = R;
    fn source(&self) -> &S {
        &self.source
    }
    fn recipients(&self) -> &[R] {
        &self.recipients
    }
}

pub trait CompletionRules {
    type Assignment: Assignment;
    type Prevention;
    type Result;
    type Prepared;
    type Binding;
    type Output;
    type Error;

    /// Validate event-level facts and initialize an unapplied plan.
    /// # Errors
    /// Refuses malformed event/prevention records.
    fn begin(&self, damage: &Batch<Self>) -> Result<Self::Prepared, Self::Error>
    where
        Self: Sized;

    /// Bind a source's scope and validate its captured riders.
    /// # Errors
    /// Refuses invalid source identities or assignment metadata.
    fn bind(&self, assignment: &Self::Assignment) -> Result<Self::Binding, Self::Error>;

    /// Accumulate recipient consequences without changing authoritative state.
    /// # Errors
    /// Refuses invalid recipients, cross-scope damage or arithmetic overflow.
    fn collect(
        &self,
        prepared: &mut Self::Prepared,
        assignment: &Self::Assignment,
        binding: &Self::Binding,
        recipient: &<Self::Assignment as Assignment>::Recipient,
    ) -> Result<(), Self::Error>;

    /// Validate aggregate consequences against the unchanged state.
    /// # Errors
    /// Refuses an inadmissible complete plan.
    fn validate(
        &self,
        prepared: &mut Self::Prepared,
        results: &[Self::Result],
    ) -> Result<(), Self::Error>;

    /// Apply the completed plan through the game's authoritative reducer/journal.
    /// # Errors
    /// The enclosing transaction owns rollback if application fails.
    fn apply(&mut self, prepared: Self::Prepared) -> Result<Self::Output, Self::Error>;
}

pub type Batch<R> = DamageEvent<
    <R as CompletionRules>::Assignment,
    <R as CompletionRules>::Prevention,
    <R as CompletionRules>::Result,
>;

/// Preserve assignment/recipient order and apply only after the complete pass.
/// Game hooks own empty-event policy, rider consequences and post-damage work.
/// # Errors
/// Propagates hook failures without applying a partially collected plan.
pub fn complete<R: CompletionRules>(
    rules: &mut R,
    damage: &Batch<R>,
) -> Result<R::Output, R::Error> {
    let mut prepared = rules.begin(damage)?;
    for assignment in &damage.assignments {
        let binding = rules.bind(assignment)?;
        for recipient in assignment.recipients() {
            rules.collect(&mut prepared, assignment, &binding, recipient)?;
        }
    }
    rules.validate(&mut prepared, &damage.results)?;
    rules.apply(prepared)
}

#[cfg(test)]
#[path = "damage_completion_tests.rs"]
mod tests;
