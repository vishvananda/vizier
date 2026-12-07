use crate::catalog::{DefinitionIndexBuilder, DefinitionIndexError};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Id(u16);
#[test]
fn index_preserves_game_order_and_failed_insertions_do_not_replace_definitions() {
    let mut index = DefinitionIndexBuilder::new(3, |id: Id| Some(usize::from(id.0)));
    index.insert("zulu", Id(0)).unwrap();
    assert_eq!(
        index.insert("alpha", Id(2)),
        Err(DefinitionIndexError::NonCanonicalId)
    );
    assert_eq!(
        index.insert("zulu", Id(1)),
        Err(DefinitionIndexError::DuplicateKey)
    );
    index.insert("alpha", Id(1)).unwrap();
    index.insert("middle", Id(2)).unwrap();
    assert_eq!(
        index.insert("overflow", Id(3)),
        Err(DefinitionIndexError::Capacity)
    );
    let index = index.finish();
    assert_eq!(index.len(), 3);
    assert_eq!(index["zulu"], Id(0));
    assert_eq!(index["alpha"], Id(1));
    assert_eq!(index["middle"], Id(2));
}
#[test]
fn empty_capacity_and_unrepresentable_ids_are_refused_without_publication() {
    let mut empty = DefinitionIndexBuilder::new(0, Some);
    assert_eq!(
        empty.insert("first", 0),
        Err(DefinitionIndexError::Capacity)
    );
    assert!(empty.finish().is_empty());
    let mut index = DefinitionIndexBuilder::new(1, |id: i64| usize::try_from(id).ok());
    assert_eq!(
        index.insert("negative", -1),
        Err(DefinitionIndexError::Capacity)
    );
    index.insert("first", 0).unwrap();
    assert_eq!(index.finish().len(), 1);
}

#[test]
fn sparse_definition_ids_stay_in_release_order_without_consuming_refusals() {
    let mut index = DefinitionIndexBuilder::new_sparse(3, Some);
    assert_eq!(index.insert("first", 40), Ok(()));
    assert_eq!(
        index.insert("hole", 39),
        Err(DefinitionIndexError::NonCanonicalId)
    );
    assert_eq!(
        index.insert("first", 90),
        Err(DefinitionIndexError::DuplicateKey)
    );
    assert_eq!(index.insert("second", 41), Ok(()));
    assert_eq!(
        index.insert("duplicate-id", 41),
        Err(DefinitionIndexError::NonCanonicalId)
    );
    assert_eq!(index.insert("third", 1_000_000), Ok(()));
    assert_eq!(
        index.insert("overflow", 1_000_001),
        Err(DefinitionIndexError::Capacity)
    );
    assert_eq!(
        index.finish().into_values().collect::<Vec<_>>(),
        vec![40, 41, 1_000_000]
    );
}
