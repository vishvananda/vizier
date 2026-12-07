//! Copy one immutable set of copiable values through a game-owned storage adapter.
/// A game separates copiable values from transient counters, damage and identities.
pub trait CopyFactory {
    type Source;
    type Values;
    type Copy;
    type Error;
    /// Read the source once, applying the game's copiable-value rules.
    ///
    /// # Errors
    /// Returns an error if the identified source has no copyable values.
    fn snapshot(&self, source: &Self::Source) -> Result<Self::Values, Self::Error>;
    /// Allocate a fresh identity and install precisely those values.
    ///
    /// # Errors
    /// Returns an allocation or storage error without installing a partial copy.
    fn instantiate(
        &mut self,
        source: &Self::Source,
        values: Self::Values,
    ) -> Result<Self::Copy, Self::Error>;
}
/// Create a copy without re-reading a source after allocation changes storage.
///
/// # Errors
/// Returns the adapter's snapshot or allocation error without further mutation.
pub fn create<F: CopyFactory>(factory: &mut F, source: &F::Source) -> Result<F::Copy, F::Error> {
    let values = factory.snapshot(source)?;
    factory.instantiate(source, values)
}
