use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
struct Counted {
    value: usize,
    clones: Arc<AtomicUsize>,
}
impl Clone for Counted {
    fn clone(&self) -> Self {
        self.clones.fetch_add(1, Ordering::Relaxed);
        Self {
            value: self.value,
            clones: Arc::clone(&self.clones),
        }
    }
}

#[test]
fn shared_appends_keep_large_prefixes_and_bound_tail_copies() {
    let clones = Arc::new(AtomicUsize::new(0));
    let row = |value| Counted {
        value,
        clones: Arc::clone(&clones),
    };
    let base = CatalogTable::from((0..4096).map(row).collect::<Vec<_>>());
    let mut child = base.clone();
    child.push(row(4096));
    assert_eq!(clones.load(Ordering::Relaxed), 0);
    assert!(std::ptr::eq(&raw const base[2048], &raw const child[2048]));
    assert_eq!(
        child.iter().map(|r| r.value).collect::<Vec<_>>(),
        (0..4097).collect::<Vec<_>>()
    );
    for value in 4097..6200 {
        let before = clones.load(Ordering::Relaxed);
        let mut next = child.clone();
        next.push(row(value));
        assert!(clones.load(Ordering::Relaxed) - before < COPY_TAIL_LIMIT);
        assert!(std::ptr::eq(&raw const base[0], &raw const next[0]));
        child = next;
    }
    assert_eq!(child.storage.chunks.len(), 4);
    for (index, row) in child.iter().enumerate() {
        assert_eq!(row.value, index);
        assert!(std::ptr::eq(row, &raw const child[index]));
    }
    assert_eq!(child.to_vec().len(), 6200);
    let mut next = child.clone();
    let before = clones.load(Ordering::Relaxed);
    next.append(&mut vec![row(6200), row(6201)]);
    assert!(clones.load(Ordering::Relaxed) - before < COPY_TAIL_LIMIT);
    assert_eq!(next.get(6201).unwrap().value, 6201);
    assert!(next.get(6202).is_none());
    next[0].value = usize::MAX;
    assert_eq!(base[0].value, 0);
    assert_eq!(child[0].value, 0);
    next.truncate(2);
    assert_eq!(next.len(), 2);
    next.clear();
    assert!(next.is_empty());
    next.push(row(1));
    assert_eq!(next[0].value, 1);
}

#[test]
fn segmented_iteration_keeps_exact_lengths_and_double_ended_order() {
    let base = CatalogTable::from((0..2048).collect::<Vec<_>>());
    let mut table = base.clone();
    table.append(&mut (2048..2052).collect());
    let mut iter = table.iter();
    assert_eq!(iter.len(), 2052);
    assert_eq!(iter.next_back(), Some(&2051));
    assert_eq!(iter.nth(2047), Some(&2047));
    assert_eq!(iter.len(), 3);
    assert_eq!(iter.next(), Some(&2048));
    assert_eq!(iter.nth_back(1), Some(&2049));
    assert_eq!(iter.len(), 0);
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next_back(), None);
    assert_eq!(table.iter().nth(usize::MAX), None);
    assert_eq!(table.iter().nth_back(usize::MAX), None);
    assert_eq!(
        table.clone().into_iter().collect::<Vec<_>>(),
        (0..2052).collect::<Vec<_>>()
    );
    assert_eq!(CatalogTable::<usize>::default().iter().len(), 0);
}

fn segment<T: Clone>(table: &mut CatalogTable<T>) {
    let mut rows = table.to_vec();
    let tail = rows.split_off(rows.len() / 2);
    let len = rows.len() + tail.len();
    let start = rows.len();
    table.storage = Arc::new(Storage {
        chunks: vec![
            Chunk {
                start: 0,
                rows: Arc::new(rows),
            },
            Chunk {
                start,
                rows: Arc::new(tail),
            },
        ],
        len,
        indices: None,
        sparse_map: None,
    });
    table.prefix = None;
}

#[test]
fn segmented_catalogs_preserve_admission_hashes_and_artifact_bytes() {
    // The vertical slice with more programs than one shared tail holds.
    let mut original = crate::test_packs::slice();
    let program = original.catalog.programs[0].clone();
    original
        .catalog
        .programs
        .append(&mut vec![program; COPY_TAIL_LIMIT]);
    original.manifest.catalog_hash = original.catalog.canonical_hash();
    let expected_bytes = crate::encode_cardpack(&original).unwrap();
    let mut edited = original.clone();
    macro_rules! segment_tables {
        ($($table:ident),+) => { $(segment(&mut edited.catalog.$table);)+ };
    }
    segment_tables!(
        cards, faces, abilities, tokens, costs, components, printings
    );
    let mut programs = edited.catalog.programs.to_vec();
    assert!(programs.len() > COPY_TAIL_LIMIT);
    let mut tail = programs.split_off(COPY_TAIL_LIMIT);
    let prefix = crate::ProgramTable::from(programs);
    edited.catalog.programs = prefix.clone();
    edited.catalog.programs.append(&mut tail);
    assert!(std::ptr::eq(
        &raw const prefix[0],
        &raw const edited.catalog.programs[0]
    ));
    edited.catalog = crate::CatalogAssembler::from_catalog(edited.catalog)
        .finish()
        .unwrap();
    assert_eq!(edited.catalog, original.catalog);
    assert_eq!(
        edited.catalog.canonical_hash(),
        original.catalog.canonical_hash()
    );
    assert_eq!(crate::encode_cardpack(&edited).unwrap(), expected_bytes);
    macro_rules! assert_still_segmented {
        ($($table:ident),+) => { $(assert_eq!(edited.catalog.$table.storage.chunks.len(), 2, stringify!($table));)+ };
    }
    assert_still_segmented!(
        cards, faces, abilities, tokens, costs, components, printings
    );
}
