//! Native recipient-stream sequencing. This module does not authorize payloads,
//! project private events, or constitute a rules-complete recipient engine.
//!
//! Use `check_payload` to bind metadata to canonical content. Validate payload
//! permissions separately, stage the corresponding semantic update, then
//! install both together only after the complete update succeeds.

pub use vizier_engine::recipient::{
    CURSOR_SCHEMA, CursorError, CursorRecord, CursorUpdate, ObservationCursor, ObservationHeader,
    Position, StreamScope,
};

#[path = "recipient_history.rs"]
pub mod history;

pub use vizier_engine::recipient::{knowledge, knowledge_batch};
