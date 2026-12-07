//! Stable hash of the already drawn incarnation and its unfinished instruction.
use crate::state::{DrawInstruction, EvaluationRequest};
use vizier_core::{CanonicalHasher, ObjectId};
pub(super) fn encode(
    hash: &mut CanonicalHasher,
    card: ObjectId,
    remainder: Option<DrawInstruction>,
) {
    hash.tag(25);
    hash.value(&card);
    hash.bool(remainder.is_some());
    if let Some(draw) = remainder {
        hash.value(&EvaluationRequest::Draw(draw));
    }
}
