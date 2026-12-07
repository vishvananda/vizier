/// Validates structural invariants for a decoded or checked domain value.
pub trait ValidateDomain {
    type Error;

    /// Checks the complete structure without mutating it.
    ///
    /// # Errors
    ///
    /// Returns a domain error for the first violated invariant.
    fn validate(&self) -> Result<(), Self::Error>;
}
