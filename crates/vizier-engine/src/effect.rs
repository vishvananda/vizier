//! Continuous-effect parts: the unit the layer evaluator orders.
//!
//! A part applies one registered operation in one layer at one timestamp and
//! declares the dependencies the ordering rules read. The layer vocabulary `L`
//! is the game's: Magic orders seven layers with power and toughness sublayers;
//! another game declares the layers its derived characteristics need. The
//! ordering code needs only that layers compare.

use crate::ids::{EffectDependencyId, EffectId, EffectKindId, Timestamp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerPart<L, T = Timestamp, I = EffectId> {
    pub layer: L,
    pub operation: EffectKindId,
    /// This part's operands in the enclosing effect's owned capture vector.
    pub capture_range: std::ops::Range<u16>,
    pub timestamp: T,
    pub depends_on: Vec<I>,
    pub reads: Vec<EffectDependencyId>,
    pub writes: Vec<EffectDependencyId>,
}

impl<L, T, I> LayerPart<L, T, I> {
    #[must_use]
    pub fn captures<'a, V>(&self, values: &'a [V]) -> Option<&'a [V]> {
        values.get(usize::from(self.capture_range.start)..usize::from(self.capture_range.end))
    }
}

impl<L: Copy, T, I> LayerPart<L, T, I> {
    /// Retain operation operands, dependency vocabulary and occurrence order.
    ///
    /// # Errors
    /// Propagates a timestamp or dependency binding failure.
    pub fn try_map_references<T2, I2, X>(
        &self,
        mut timestamp: impl FnMut(&T) -> Result<T2, X>,
        mut effect: impl FnMut(&I) -> Result<I2, X>,
    ) -> Result<LayerPart<L, T2, I2>, X> {
        Ok(LayerPart {
            layer: self.layer,
            operation: self.operation,
            capture_range: self.capture_range.clone(),
            timestamp: timestamp(&self.timestamp)?,
            depends_on: self
                .depends_on
                .iter()
                .map(&mut effect)
                .collect::<Result<_, _>>()?,
            reads: self.reads.clone(),
            writes: self.writes.clone(),
        })
    }
}

#[cfg(test)]
#[path = "effect_tests.rs"]
mod tests;
