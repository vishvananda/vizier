//! The viewer-projection contract: handles are private to one viewer and one
//! epoch, stable while an object stays in sight, and revoked by pruning and
//! by identity rotation.

use std::collections::BTreeMap;

use vizier_core::{DenseId, ObjectId, PlayerId};
use vizier_engine::projection::{IdentityBoundary, ViewerProjection};

/// Checks the projection contract over at least two distinct objects.
///
/// # Panics
///
/// Panics with the first violated contract, or when fewer than two distinct
/// objects are supplied.
pub fn check_projection_contract(viewer: PlayerId, objects: &[ObjectId]) {
    assert!(objects.len() >= 2, "the contract needs two objects");
    assert!(
        objects[0] != objects[1],
        "the contract needs two distinct objects"
    );
    let (first, second) = (objects[0], objects[1]);
    let mut projection = ViewerProjection::new(viewer, 1);
    assert_eq!(projection.viewer(), viewer);
    assert_eq!(projection.epoch(), 1);
    assert_eq!(
        projection.issued_handle(first),
        None,
        "no handle before first sight"
    );

    let boundary: IdentityBoundary = (DenseId::from_index(0), DenseId::from_index(0), None);
    projection.begin_projection(BTreeMap::from([(boundary, 1)]));
    let handle = projection.handle(first);
    assert_eq!(projection.handle(first), handle, "a handle is stable");
    assert_eq!(projection.resolve(handle), Some(first), "a handle resolves");
    assert_eq!(projection.issued_handle(first), Some(handle));
    let lineage = projection.lineage(first);
    assert_eq!(projection.lineage(first), lineage, "a lineage is stable");
    let other = projection.handle(second);
    assert_ne!(handle, other, "distinct objects get distinct handles");
    projection.finish_projection();
    assert_eq!(
        projection.resolve(handle),
        Some(first),
        "seen handles survive"
    );

    projection.begin_projection(BTreeMap::from([(boundary, 1)]));
    projection.handle(first);
    projection.finish_projection();
    assert_eq!(
        projection.resolve(other),
        None,
        "an unseen object's handle is pruned"
    );
    assert_eq!(projection.issued_handle(second), None);

    projection.begin_projection(BTreeMap::from([(boundary, 2)]));
    assert_eq!(projection.epoch(), 2, "a changed identity epoch rotates");
    assert_eq!(
        projection.issued_handle(first),
        None,
        "rotation revokes every handle"
    );
    assert_eq!(projection.resolve(handle), None);
    projection.finish_projection();

    // Handle namespaces are per viewer: the same number may name different
    // objects for different viewers, and a viewer's handle never resolves to an
    // object that viewer did not see.
    let mut other_viewer = ViewerProjection::new(PlayerId(viewer.0 + 1), 1);
    other_viewer.begin_projection(BTreeMap::new());
    other_viewer.handle(second);
    assert_ne!(
        other_viewer.resolve(handle),
        Some(first),
        "a handle never crosses viewers"
    );
    assert_eq!(
        other_viewer.issued_handle(first),
        None,
        "a viewer has no handle for an object it never saw"
    );
}
