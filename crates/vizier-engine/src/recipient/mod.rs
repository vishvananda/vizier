//! Native recipient-stream sequencing. This module does not authorize payloads,
//! project private events, or constitute a rules-complete recipient engine.
//!
//! Use `check_payload` to bind metadata to canonical content. Validate payload
//! permissions separately, stage the corresponding semantic update, then
//! install both together only after the complete update succeeds.

use vizier_core::{Hash256, PlayerId};

/// Native cursor contract, independent of the existing UI and checkpoint codecs.
pub const CURSOR_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamScope {
    /// Fresh recipient stream identity, not a private match/allocator identifier.
    pub session: [u8; 16],
    pub recipient: PlayerId,
    pub rules: Hash256,
    pub content: Hash256,
    pub schema: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// Contiguous recipient-local sequence, never an authoritative event number.
    pub sequence: u64,
    /// Digest of canonical permitted data only; not the private event-chain hash.
    pub digest: Hash256,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservationHeader {
    pub scope: StreamScope,
    pub previous: Position,
    pub next: Position,
}

/// Serializable metadata record; a rules/knowledge checkpoint is still required.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorRecord {
    pub scope: StreamScope,
    pub head: Position,
    /// Previous position of the last receipt; its scope and next position are
    /// already stored above. Older duplicates require resynchronization.
    pub last: Option<Position>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObservationCursor(CursorRecord);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorError {
    UnsupportedSchema,
    InvalidSession,
    ScopeMismatch,
    InvalidSequence,
    SequenceExhausted,
    Gap,
    Stale,
    ConflictingDuplicate,
    PreviousDigestMismatch,
    PayloadDigestMismatch,
    InvalidCheckpoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorUpdate {
    Duplicate,
    Next(ObservationCursor),
}

impl ObservationCursor {
    /// Starts from an independently validated recipient checkpoint. Missing
    /// optional observation memory does not prevent starting a fresh stream.
    ///
    /// # Errors
    /// Rejects unknown schemas and the reserved empty session identifier.
    pub fn new(scope: StreamScope, head: Position) -> Result<Self, CursorError> {
        Self::restore(CursorRecord {
            scope,
            head,
            last: None,
        })
    }

    /// Restores cursor metadata, not the rules or knowledge payload itself.
    ///
    /// # Errors
    /// Rejects inconsistent receipts, unsupported schemas and empty sessions.
    pub fn restore(record: CursorRecord) -> Result<Self, CursorError> {
        if record.scope.schema != CURSOR_SCHEMA {
            return Err(CursorError::UnsupportedSchema);
        }
        if record.scope.session == [0; 16] {
            return Err(CursorError::InvalidSession);
        }
        if let Some(last) = record.last {
            validate_successor(last, record.head).map_err(|_| CursorError::InvalidCheckpoint)?;
        }
        Ok(Self(record))
    }

    #[must_use]
    pub const fn record(&self) -> CursorRecord {
        self.0
    }

    /// Checks ordering without changing this cursor. Caller must verify the
    /// digest against the permitted payload, including on duplicate delivery.
    /// Only install a `Next` cursor after semantic batch validation succeeds.
    ///
    /// # Errors
    /// Rejects mixed scopes, gaps, stale/conflicting deliveries, broken digest
    /// links and arithmetic overflow. No rejection advances the stream.
    pub fn check(&self, header: ObservationHeader) -> Result<CursorUpdate, CursorError> {
        if header.scope != self.0.scope {
            return Err(CursorError::ScopeMismatch);
        }
        validate_successor(header.previous, header.next)?;
        if header.next.sequence == self.0.head.sequence {
            return match self.0.last {
                Some(last) if last == header.previous && self.0.head == header.next => {
                    Ok(CursorUpdate::Duplicate)
                }
                Some(_) => Err(CursorError::ConflictingDuplicate),
                None => Err(CursorError::Stale),
            };
        }
        if header.previous.sequence < self.0.head.sequence {
            return Err(CursorError::Stale);
        }
        if header.previous.sequence > self.0.head.sequence {
            return Err(CursorError::Gap);
        }
        if header.previous.digest != self.0.head.digest {
            return Err(CursorError::PreviousDigestMismatch);
        }
        Ok(CursorUpdate::Next(Self(CursorRecord {
            scope: self.0.scope,
            head: header.next,
            last: Some(header.previous),
        })))
    }
}

fn validate_successor(previous: Position, next: Position) -> Result<(), CursorError> {
    let sequence = previous
        .sequence
        .checked_add(1)
        .ok_or(CursorError::SequenceExhausted)?;
    if next.sequence != sequence {
        return Err(CursorError::InvalidSequence);
    }
    Ok(())
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;

#[path = "digest.rs"]
mod digest;

pub mod knowledge;
pub mod knowledge_batch;
