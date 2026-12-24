use super::*;

fn required_search(edges: &[&[(usize, usize)]], capacities: &[usize], groups: usize) -> Search {
    let mut search = super::tests::search(edges, capacities, groups);
    for group in &mut search.groups {
        group.minimum = 1;
        group.required = 1;
    }
    // Each group that some blocker can block has one open shared requirement.
    let open = search
        .blockers
        .iter()
        .flat_map(|blocker| blocker.edges.iter().map(|edge| edge.group))
        .collect::<std::collections::BTreeSet<_>>();
    search.pending = open
        .iter()
        .map(|group| search.groups[*group].required)
        .sum();
    // An admissible bound may count the same requirement more than once.
    for index in (0..search.blockers.len()).rev() {
        search.upper[index] = search.upper[index + 1]
            + search.blockers[index]
                .edges
                .iter()
                .take(search.blockers[index].capacity)
                .map(|edge| edge.requirements + 1)
                .sum::<usize>();
    }
    search
}

pub(super) fn attacker_requirement_scores_once_and_competing_attackers_share_capacity() {
    let mut one = required_search(&[&[(0, 0)], &[(0, 0)]], &[1, 1], 1);
    assert_eq!(
        one.maximum(),
        1,
        "additional blockers do not repeat a requirement"
    );
    assert_eq!(
        one.minimum_contribution(0, 1),
        0,
        "either blocker may stay back"
    );
    let mut competing = required_search(&[&[(0, 0), (1, 0)]], &[1], 2);
    assert_eq!(
        competing.maximum(),
        1,
        "one blocker may choose either attacker"
    );
    assert_eq!(competing.minimum_contribution(0, 1), 1);
    let mut enough = required_search(&[&[(0, 0), (1, 0)], &[(0, 0), (1, 0)]], &[1, 1], 2);
    assert_eq!(
        enough.maximum(),
        2,
        "split blockers to satisfy both attackers"
    );
    assert_eq!(enough.minimum_contribution(0, 2), 1);
}

pub(super) fn attacker_requirement_respects_menace_capacity_and_lure() {
    let mut menace = required_search(&[&[(0, 0)]], &[1], 1);
    menace.groups[0].minimum = 2;
    assert_eq!(
        menace.maximum(),
        0,
        "requirements never override restrictions"
    );
    let mut supported = required_search(&[&[(0, 0)], &[(0, 0)]], &[1, 1], 1);
    supported.groups[0].minimum = 2;
    assert_eq!(supported.maximum(), 1);
    assert_eq!(supported.minimum_contribution(0, 1), 1);
    supported.groups[0].maximum = Some(1);
    assert_eq!(
        supported.maximum(),
        0,
        "menace and at-most-one cannot both hold"
    );
    let mut lure = required_search(&[&[(0, 1), (1, 0)], &[(0, 1), (1, 0)]], &[1, 1], 2);
    assert_eq!(
        lure.maximum(),
        3,
        "two Lure blocks tie with satisfying both attackers"
    );
    let mut unlimited = required_search(&[&[(0, 0), (1, 0)]], &[2], 2);
    assert_eq!(unlimited.maximum(), 2);
}
