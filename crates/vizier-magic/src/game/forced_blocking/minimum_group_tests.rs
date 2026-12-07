use super::*;

pub(super) fn three_blocker_minimum_preserves_maximal_legal_requirements() {
    for available in 0..=4 {
        let edges = vec![&[(0, 1)][..]; available];
        let mut search = tests::search(&edges, &vec![1; available], 1);
        search.groups[0].minimum = 3;
        assert_eq!(search.maximum(), if available >= 3 { available } else { 0 });
    }
    let mut incompatible = tests::search(&[&[(0, 1)], &[(0, 1)], &[(0, 1)]], &[1, 1, 1], 1);
    incompatible.groups[0].minimum = 3;
    incompatible.groups[0].maximum = Some(1);
    assert_eq!(incompatible.maximum(), 0);
    let mut competing = tests::search(
        &[&[(0, 1)], &[(0, 1), (1, 1)], &[(0, 1)], &[(1, 1)]],
        &[1, 1, 1, 1],
        2,
    );
    competing.groups[0].minimum = 3;
    competing.groups[1].minimum = 1;
    assert_eq!(competing.maximum(), 4);
}
