//! Stable recipient ordering for membership-only object choices.
use super::ViewerProjection;
use vizier_core::ObjectId;
pub(super) fn candidates(
    projection: &mut ViewerProjection,
    objects: &[ObjectId],
    sorted: bool,
) -> Vec<u64> {
    let mut handles = objects
        .iter()
        .map(|object| projection.handle(*object))
        .collect::<Vec<_>>();
    if sorted {
        handles.sort_unstable();
    }
    handles
}
