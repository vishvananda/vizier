use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn sparse_rows_preserve_ids_and_copy_only_selected_payloads() {
    #[derive(Debug)]
    struct Row(Arc<AtomicUsize>, usize);
    impl Clone for Row {
        fn clone(&self) -> Self {
            self.0.fetch_add(1, Ordering::Relaxed);
            Self(Arc::clone(&self.0), self.1)
        }
    }
    let copies = Arc::new(AtomicUsize::new(0));
    let full = CatalogTable::from(
        (0..30_000)
            .map(|i| Row(Arc::clone(&copies), i))
            .collect::<Vec<_>>(),
    );
    let source = Arc::downgrade(&full.storage);
    let mut selected = full.select(&[7, 29_999]).unwrap();
    assert_eq!(copies.load(Ordering::Relaxed), 2);
    assert_eq!(selected.len(), 2);
    assert_eq!(selected.index_extent(), 30_000);
    assert_eq!(selected.indices().collect::<Vec<_>>(), [7, 29_999]);
    assert_eq!(selected.get(7).unwrap().1, 7);
    assert!(selected.get(0).is_none());
    assert!(selected.get(1).is_none());
    assert!(selected.get(30_000).is_none());
    drop(full);
    assert!(
        source.upgrade().is_none(),
        "subset must release the full corpus"
    );
    assert_eq!(Arc::strong_count(&copies), 3, "only two payloads survive");
    selected[29_999].1 = 11;
    assert_eq!(selected.last().unwrap().1, 11);
    let mapped = selected.map(|row| row.1);
    assert_eq!(
        mapped.indexed().collect::<Vec<_>>(),
        [(7, &7), (29_999, &11)]
    );
}

#[test]
fn sparse_forks_edits_and_appends_keep_the_index_namespace() {
    let base = CatalogTable::from_indexed(vec![(10, 'a'), (1_000_000, 'b')]).unwrap();
    let mut child = base.clone();
    child.push('c');
    child.append(&mut vec!['d', 'e']);
    assert!(child.extends(&base));
    assert_eq!(child.len(), 5);
    assert_eq!(
        child.indices().collect::<Vec<_>>(),
        [10, 1_000_000, 1_000_001, 1_000_002, 1_000_003]
    );
    assert_eq!(child[1_000_001], 'c');
    assert_eq!(base.get(1_000_001), None);
    assert_eq!(child.get_mut(0), None);
    child.swap(10, 1_000_003);
    assert_eq!(child[10], 'e');
    assert_eq!(base[10], 'a');
    assert!(!child.extends(&base));
    child.truncate(2);
    assert_eq!(child.indices().collect::<Vec<_>>(), [10, 1_000_000]);
    child.push('f');
    assert_eq!(child[1_000_001], 'f');
    child.clear();
    assert!(child.is_dense());
    assert_eq!(child.index_extent(), 0);
    child.push('g');
    assert_eq!(child[0], 'g');
}

#[test]
fn sparse_iteration_equality_and_admission_distinguish_indices_from_positions() {
    let table = CatalogTable::from_indexed(vec![(4, 8), (12, 9), (99, 10)]).unwrap();
    let mut rows = table.indexed();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.next_back(), Some((99, &10)));
    assert_eq!(rows.next(), Some((4, &8)));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows.next(), Some((12, &9)));
    assert_eq!(rows.next(), None);
    assert_ne!(table, CatalogTable::from(vec![8, 9, 10]));
    assert_ne!(
        table,
        CatalogTable::from_indexed(vec![(5, 8), (12, 9), (99, 10)]).unwrap()
    );
    assert_eq!(
        table
            .select(&[4, 99])
            .unwrap()
            .indices()
            .collect::<Vec<_>>(),
        [4, 99]
    );
    assert!(matches!(
        table.select(&[4, 5]),
        Err(CatalogTableError::MissingIndex(5))
    ));
    assert!(matches!(
        table.select(&[4, 4]),
        Err(CatalogTableError::NonCanonicalIndices)
    ));
    for indices in [vec![(1, 1), (1, 2)], vec![(2, 1), (1, 2)]] {
        assert_eq!(
            CatalogTable::from_indexed(indices).unwrap_err(),
            CatalogTableError::NonCanonicalIndices
        );
    }
    assert_eq!(
        CatalogTable::from_indexed(vec![(usize::MAX, 1)]).unwrap_err(),
        CatalogTableError::IndexCapacity
    );
    let high = CatalogTable::from_indexed(vec![(usize::MAX - 1, 42)]).unwrap();
    assert_eq!(high.len(), 1);
    assert_eq!(high.index_extent(), usize::MAX);
    assert_eq!(high[usize::MAX - 1], 42);
    assert!(CatalogTable::<()>::from_indexed(vec![]).unwrap().is_dense());
}

#[test]
fn selecting_all_dense_rows_keeps_artifact_bytes_and_hashes() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap();
    let mut selected = original.clone();
    macro_rules! select_all {
        ($($field:ident),+) => { $(
            selected.catalog.$field = original.catalog.$field.select(
                &(0..original.catalog.$field.len()).collect::<Vec<_>>()
            ).unwrap();
            assert!(selected.catalog.$field.is_dense());
        )+ };
    }
    select_all!(
        cards, faces, abilities, tokens, costs, components, printings
    );
    selected.catalog.programs = original
        .catalog
        .programs
        .select(&(0..original.catalog.programs.len()).collect::<Vec<_>>())
        .unwrap()
        .into();
    selected.catalog = crate::CatalogAssembler::from_catalog(selected.catalog)
        .finish()
        .unwrap();
    assert_eq!(original.catalog, selected.catalog);
    assert_eq!(
        original.catalog.canonical_hash(),
        selected.catalog.canonical_hash()
    );
    assert_eq!(
        crate::encode_cardpack(&original).unwrap(),
        crate::encode_cardpack(&selected).unwrap()
    );
}

#[test]
fn sparse_cost_and_program_indices_enter_hashes_and_cannot_use_whole_pack_format() {
    let original = crate::load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .unwrap();
    let mut first = original.clone();
    first.catalog.costs =
        CatalogTable::from_indexed(vec![(3, original.catalog.costs[0].clone())]).unwrap();
    let mut second = first.clone();
    second.catalog.costs =
        CatalogTable::from_indexed(vec![(4, original.catalog.costs[0].clone())]).unwrap();
    assert_ne!(
        first.catalog.canonical_hash(),
        second.catalog.canonical_hash()
    );
    assert!(crate::encode_cardpack(&first).is_err());
    assert!(crate::validate_catalog(&first.catalog, &first.ruleset).is_err());
    first.catalog.costs = original.catalog.costs.clone();
    second.catalog.costs = original.catalog.costs.clone();
    first.catalog.programs =
        CatalogTable::from_indexed(vec![(3, original.catalog.programs[0].clone())])
            .unwrap()
            .into();
    second.catalog.programs =
        CatalogTable::from_indexed(vec![(4, original.catalog.programs[0].clone())])
            .unwrap()
            .into();
    assert_ne!(
        first.catalog.canonical_hash(),
        second.catalog.canonical_hash()
    );
    assert!(crate::encode_cardpack(&first).is_err());
    assert!(crate::validate_catalog(&first.catalog, &first.ruleset).is_err());
    let mut table = CatalogTable::from_indexed(vec![(0, 'a'), (9, 'b')]).unwrap();
    table.truncate(1);
    assert!(table.is_dense());
    assert_eq!(table, CatalogTable::from(vec!['a']));
    table.truncate(0);
    assert!(table.is_dense());
    assert_eq!(table.index_extent(), 0);
}
