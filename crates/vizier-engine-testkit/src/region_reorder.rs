use vizier_core::{GenerationalArena, ObjectId};
use vizier_engine::ids::RegionId;
use vizier_engine::region::{RegionOrder, RegionScope, RegionState, VisibilityPolicy};
use vizier_engine::region_reorder::{Reorder, ReorderPolicy, apply};

pub(crate) fn contract() {
    let first = ObjectId::from_parts(1, 1);
    let second = ObjectId::from_parts(2, 1);
    let before = [first, second];
    let after = [second, first];
    let make = || RegionState::<(), ()> {
        id: RegionId::from_index(1),
        kind: (),
        scope: RegionScope::Shared,
        order: RegionOrder::Unordered,
        visibility: VisibilityPolicy::Public,
        loose_objects: before.to_vec().into(),
        containers: GenerationalArena::default(),
        identity_epoch: 7,
    };
    let change = || Reorder {
        before: &before,
        after: &after,
        affected: &before,
        before_epoch: 7,
        after_epoch: 8,
    };
    let mut region = make();
    assert!(apply(&mut region, change(), ReorderPolicy::OrderedOnly).is_err());
    assert_eq!(region.loose_objects, before);
    assert_eq!(region.identity_epoch, 7);
    apply(&mut region, change(), ReorderPolicy::ConcealedUnordered).unwrap();
    assert_eq!(region.loose_objects, after);
    assert_eq!(region.identity_epoch, 8);
    assert!(apply(&mut region, change(), ReorderPolicy::ConcealedUnordered).is_err());
    for (selected, epoch, replacement) in [
        (vec![], 8, after.to_vec()),
        (vec![first, first], 8, after.to_vec()),
        (vec![first], 9, after.to_vec()),
        (vec![first], 8, vec![first, first]),
    ] {
        let mut region = make();
        assert!(
            apply(
                &mut region,
                Reorder {
                    before: &before,
                    after: &replacement,
                    affected: &selected,
                    before_epoch: 7,
                    after_epoch: epoch
                },
                ReorderPolicy::ConcealedUnordered
            )
            .is_err()
        );
        assert_eq!(region.loose_objects, before);
        assert_eq!(region.identity_epoch, 7);
    }
}
