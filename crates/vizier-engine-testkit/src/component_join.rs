//! Contracts for an ordered, owner-preserving physical component union.
use vizier_engine::component_join::{JoinError, owned_union};

/// # Panics
/// Panics if joining loses, duplicates, reorders or changes ownership of a part.
pub fn check_component_join_contract() {
    check_controller_selection_contract();
    assert_eq!(owned_union(&1, [(7, 1), (3, 1)]), Ok(vec![7, 3]));
    assert_eq!(
        owned_union(&1, [(7, 1), (7, 1)]),
        Err(JoinError::DuplicateComponent)
    );
    assert_eq!(
        owned_union(&1, [(7, 1), (3, 2)]),
        Err(JoinError::DifferentOwner)
    );
    assert_eq!(owned_union::<u32, u32>(&1, []), Err(JoinError::Empty));
}

fn check_controller_selection_contract() {
    let query = |object: &u8| {
        Ok::<_, ()>(match object {
            1 => Some(1),
            2 | 3 => Some(2),
            _ => None,
        })
    };
    assert_eq!(
        vizier_engine::target_filter::controlled_by_other([3, 1, 4, 2], &1, query),
        Ok(vec![3, 2])
    );
    assert_eq!(
        vizier_engine::target_filter::controlled_by_other([1, 2], &1, |_| Err::<Option<u8>, _>(
            "query"
        )),
        Err("query")
    );
}
