//! Stored choices with typed identity, provenance and game-supplied lifetimes.
use crate::ids::{DesignationKindId, DesignationOccurrenceId, Timestamp};
use vizier_core::{CanonicalEncode, CanonicalHasher};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignationState<I, V, S, T, D> {
    pub id: I,
    pub kind: DesignationKindId,
    pub slot: u16,
    pub value: V,
    pub source: S,
    pub created_at: T,
    pub duration: D,
}

impl<V: CanonicalEncode, S: CanonicalEncode, D: CanonicalEncode> CanonicalEncode
    for DesignationState<DesignationOccurrenceId, V, S, Timestamp, D>
{
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        let Self {
            id,
            kind,
            slot,
            value,
            source,
            created_at,
            duration,
        } = self;
        hash.u64(id.0);
        hash.u32(kind.0);
        hash.u32(u32::from(*slot));
        hash.value(value);
        hash.value(source);
        hash.u64(created_at.0);
        hash.value(duration);
    }
}

impl<I, V, S, T, D> DesignationState<I, V, S, T, D> {
    /// Rebind a stored record without replacing it with a currently effective
    /// scalar. Visibility, bounds and complete local validation belong to callers.
    ///
    /// # Errors
    /// Propagates missing bindings without mutating or returning a partial record.
    pub fn try_map_references<I2, V2, S2, T2, D2, E>(
        &self,
        mut occurrence: impl FnMut(&I) -> Result<I2, E>,
        mut value: impl FnMut(&V) -> Result<V2, E>,
        mut source: impl FnMut(&S) -> Result<S2, E>,
        mut timestamp: impl FnMut(&T) -> Result<T2, E>,
        mut duration: impl FnMut(&D) -> Result<D2, E>,
    ) -> Result<DesignationState<I2, V2, S2, T2, D2>, E> {
        Ok(DesignationState {
            id: occurrence(&self.id)?,
            kind: self.kind,
            slot: self.slot,
            value: value(&self.value)?,
            source: source(&self.source)?,
            created_at: timestamp(&self.created_at)?,
            duration: duration(&self.duration)?,
        })
    }
}
