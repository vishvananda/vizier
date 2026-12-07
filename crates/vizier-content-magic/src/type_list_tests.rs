use super::TypeList;

#[test]
fn clones_preserve_order_duplicates_and_independent_mutation_across_spills() {
    for length in [0, 1, 2, 3, 4, 8, 24, 128, 1025] {
        let values: Vec<_> = (0..length).map(|index| (index * 7) % 13).collect();
        let original = TypeList::from(values.clone());
        let mut copied = original.clone();
        assert_eq!(copied, values);
        for value in &mut copied {
            *value += 100;
        }
        assert_eq!(original, values);
        assert_eq!(original.clone().into_vec(), values);
        assert_eq!(
            copied.into_iter().collect::<Vec<_>>(),
            values.iter().map(|v| v + 100).collect::<Vec<_>>()
        );
    }
}

#[test]
fn reused_lists_match_vec_when_crossing_inline_and_spilled_lengths() {
    let mut expected = Vec::with_capacity(1025);
    let mut actual = TypeList::from(Vec::with_capacity(1025));
    for length in [1025, 1, 24, 0, 2, 3, 128, 2, 0] {
        let next: Vec<_> = (0..length).rev().collect();
        expected.clone_from(&next);
        actual.clone_from(&TypeList::from(next));
        assert_eq!(actual, expected);
        actual.extend([7, 7, 3]);
        expected.extend([7, 7, 3]);
        actual.sort_unstable();
        expected.sort_unstable();
        actual.dedup();
        expected.dedup();
        actual.retain(|value| value % 2 != 0);
        expected.retain(|value| value % 2 != 0);
        assert_eq!(actual, expected);
    }
}
