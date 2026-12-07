//! Region-policy projection. Games supply the effective policy, including live rules.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::region::{RegionOrder, VisibilityPolicy};
use vizier_core::PlayerId;

/// The objects visible under the effective policy, preserving physical order.
/// A top-public policy exposes only the current top, never a remembered object.
#[must_use]
pub fn visible_objects<T>(
    objects: &[T],
    order: RegionOrder,
    visibility: VisibilityPolicy,
    owner: Option<PlayerId>,
    viewer: PlayerId,
) -> &[T] {
    match visibility {
        VisibilityPolicy::Public => objects,
        VisibilityPolicy::OwnerOnly if owner == Some(viewer) => objects,
        VisibilityPolicy::TopPublic => match order {
            RegionOrder::TopAtStart => objects.get(..1).unwrap_or_default(),
            RegionOrder::TopAtEnd | RegionOrder::Unordered | RegionOrder::Cyclic => objects
                .get(objects.len().saturating_sub(1)..)
                .unwrap_or_default(),
        },
        VisibilityPolicy::OwnerOnly | VisibilityPolicy::Hidden => &[],
    }
}
