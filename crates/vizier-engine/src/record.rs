//! Extension state with game-owned identities, schemas, fields and lifetimes.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionRecord<I, G, S, O, V, T> {
    pub id: I,
    /// The record's lifetime scope; zone-following does not cross game boundaries.
    pub game: G,
    pub schema: S,
    pub owner: O,
    pub fields: Vec<Option<V>>,
    pub status: RecordStatus<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordStatus<T> {
    Live,
    Tombstone { removed_at: T },
}

impl<T> RecordStatus<T> {
    /// Retire a live record once. Existing tombstones retain their original
    /// removal evidence. Returns whether this call changed the status.
    pub fn retire(&mut self, removed_at: T) -> bool {
        match self {
            Self::Live => {
                *self = Self::Tombstone { removed_at };
                true
            }
            Self::Tombstone { .. } => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldError<E> {
    FieldCount,
    MissingRequired,
    Value(E),
    AggregateLimit,
}

/// Validate positional fields in schema order, retaining absent optional slots.
/// The game validates each present value and reports its aggregate item count.
/// # Errors
/// Refuses an incorrect field count, a missing required field, the first invalid
/// value, or a total exceeding the supplied bound. No record is mutated.
pub fn validate_fields<F, V, E>(
    fields: &[F],
    values: &[Option<V>],
    maximum_items: usize,
    required: impl Fn(&F) -> bool,
    mut validate: impl FnMut(&F, &V) -> Result<usize, E>,
) -> Result<(), FieldError<E>> {
    if fields.len() != values.len() {
        return Err(FieldError::FieldCount);
    }
    let mut aggregate = 0_usize;
    for (field, value) in fields.iter().zip(values) {
        let Some(value) = value else {
            if required(field) {
                return Err(FieldError::MissingRequired);
            }
            continue;
        };
        aggregate = aggregate.saturating_add(validate(field, value).map_err(FieldError::Value)?);
    }
    if aggregate > maximum_items {
        Err(FieldError::AggregateLimit)
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "record_tests.rs"]
mod tests;
