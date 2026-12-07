use vizier_core::PlayerId;
use vizier_engine::region::{RegionOrder, VisibilityPolicy};
use vizier_engine::region_visibility::visible_objects;

pub(crate) fn effective_visibility_follows_top_order_and_revocation() {
    let a = PlayerId(1);
    let b = PlayerId(2);
    for viewer in [a, b] {
        for (order, expected) in [
            (RegionOrder::TopAtStart, &[1][..]),
            (RegionOrder::TopAtEnd, &[3][..]),
        ] {
            assert_eq!(
                visible_objects(
                    &[1, 2, 3],
                    order,
                    VisibilityPolicy::TopPublic,
                    Some(a),
                    viewer
                ),
                expected
            );
            assert_eq!(
                visible_objects(&[1, 2], order, VisibilityPolicy::TopPublic, Some(a), viewer),
                if order == RegionOrder::TopAtStart {
                    &[1]
                } else {
                    &[2]
                }
            );
            assert!(
                visible_objects::<u8>(&[], order, VisibilityPolicy::TopPublic, Some(a), viewer)
                    .is_empty()
            );
            assert!(
                visible_objects(&[1, 2, 3], order, VisibilityPolicy::Hidden, Some(a), viewer)
                    .is_empty()
            );
        }
    }
    assert_eq!(
        visible_objects(
            &[1, 2],
            RegionOrder::TopAtEnd,
            VisibilityPolicy::OwnerOnly,
            Some(a),
            a
        ),
        &[1, 2]
    );
    assert!(
        visible_objects(
            &[1, 2],
            RegionOrder::TopAtEnd,
            VisibilityPolicy::OwnerOnly,
            Some(a),
            b
        )
        .is_empty()
    );
}
