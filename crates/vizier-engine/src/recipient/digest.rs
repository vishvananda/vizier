//! Canonical record integrity, separate from source disclosure and rule validity.
use vizier_core::{CanonicalEncode, CanonicalHasher, Hash256};

use super::{
    CursorError, CursorUpdate, ObservationCursor, ObservationHeader, Position, StreamScope,
};

impl ObservationHeader {
    /// Constructs a header for an already permitted, bounded typed payload.
    /// The payload encoder must include its semantic family/variant tags.
    /// This helper cannot establish that a payload is recipient-safe.
    ///
    /// # Errors
    /// Rejects invalid stream scopes and sequence exhaustion before hashing.
    pub fn for_payload(
        scope: StreamScope,
        previous: Position,
        payload: &impl CanonicalEncode,
    ) -> Result<Self, CursorError> {
        ObservationCursor::new(scope, previous)?;
        let sequence = previous
            .sequence
            .checked_add(1)
            .ok_or(CursorError::SequenceExhausted)?;
        let mut header = Self {
            scope,
            previous,
            next: Position {
                sequence,
                digest: Hash256::ZERO,
            },
        };
        header.next.digest = digest(&header, payload);
        Ok(header)
    }
}

impl ObservationCursor {
    /// Verifies metadata and its binding to the canonical payload, including
    /// duplicate deliveries. This does not validate payload visibility or rules.
    /// Bound and validate decoded payloads before this traversal. Install the
    /// returned cursor only after the complete semantic update succeeds.
    ///
    /// # Errors
    /// Returns cursor errors before hashing rejected metadata, or a digest error
    /// when the supplied typed payload does not match the record commitment.
    pub fn check_payload(
        &self,
        header: ObservationHeader,
        payload: &impl CanonicalEncode,
    ) -> Result<CursorUpdate, CursorError> {
        let update = self.check(header)?;
        if digest(&header, payload) != header.next.digest {
            return Err(CursorError::PayloadDigestMismatch);
        }
        Ok(update)
    }
}

fn digest(header: &ObservationHeader, payload: &impl CanonicalEncode) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-recipient-observation-v1");
    hash.u32(header.scope.schema);
    hash.bytes(&header.scope.session);
    hash.value(&header.scope.recipient);
    hash.hash(header.scope.rules);
    hash.hash(header.scope.content);
    hash.u64(header.previous.sequence);
    hash.hash(header.previous.digest);
    hash.u64(header.next.sequence);
    hash.value(payload);
    hash.finish()
}

#[cfg(test)]
#[path = "digest_tests.rs"]
mod tests;
