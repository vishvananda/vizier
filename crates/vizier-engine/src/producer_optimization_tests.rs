use super::*;
#[path = "producer_optimization_fixture.rs"]
mod fixture;
use fixture::{Rules, groups, limits, option, rows};

fn kinds(rules: &Rules) -> Vec<Vec<u8>> {
    rules
        .payments
        .iter()
        .map(|payment| payment.iter().map(|unit| unit.kind).collect())
        .collect()
}

#[test]
fn equivalent_options_visit_each_output_multiset_once_in_stable_order() {
    let rows = rows();
    let mut optimized = Rules::new(&rows, 3);
    let mut progress = Progress::default();
    assert!(equivalent(
        &mut optimized,
        &rows,
        &[],
        limits(),
        &mut progress
    ));
    assert_eq!(
        kinds(&optimized),
        vec![vec![0, 0, 0], vec![0, 0, 1], vec![0, 1, 1], vec![1, 1, 1]]
    );
    assert_eq!(progress.visited, 10);
    assert_eq!(optimized.plans, vec![vec![1, 2, 3]; 4]);
    let mut exhaustive = Rules::new(&rows, 3);
    assert!(crate::producer_plan::search(
        &mut exhaustive,
        crate::producer_plan::SearchConfig {
            activation_count: 3,
            order_sensitive: false,
            penalty_ceiling: u64::MAX,
            visit_limit: None,
        },
        &[],
        &[],
        &mut 0
    ));
    assert_eq!(exhaustive.plans.len(), 8);
    let multisets = kinds(&exhaustive)
        .into_iter()
        .map(|mut kinds| {
            kinds.sort_unstable();
            kinds
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(multisets, kinds(&optimized).into_iter().collect());
}

#[test]
fn fixed_groups_choose_preferred_prefixes_then_materialize_in_canonical_order() {
    let groups = groups();
    let mut rules = Rules::new(&groups, 2);
    let mut progress = Progress::default();
    assert!(fixed_groups(
        &mut rules,
        &groups,
        &[],
        GroupConfig {
            activation_count: 2,
            limits: limits()
        },
        &mut progress
    ));
    assert_eq!(rules.plans, vec![vec![2, 9], vec![5, 9], vec![1, 5]]);
    assert_eq!(kinds(&rules), vec![vec![1, 1], vec![0, 1], vec![0, 0]]);
    assert_eq!((progress.visited, progress.combinations), (7, 3));
    assert_eq!(rules.paid.get(), 0);
    assert_eq!(
        rules.visits,
        vec![
            (0, false),
            (0, false),
            (2, false),
            (1, false),
            (2, false),
            (2, false),
            (2, false)
        ]
    );
    rules.needed = 3;
    rules.plans.clear();
    let mut progress = Progress::default();
    assert!(fixed_groups(
        &mut rules,
        &groups,
        &[],
        GroupConfig {
            activation_count: 2,
            limits: limits()
        },
        &mut progress
    ));
    assert_eq!(progress.combinations, 3);
    assert!(rules.plans.is_empty());
}

#[test]
fn exhausted_search_retains_only_valid_candidates_and_counts_visits_across_calls() {
    let groups = groups();
    let mut rules = Rules::new(&groups, 2);
    let mut progress = Progress::default();
    let config = GroupConfig {
        activation_count: 2,
        limits: Limits {
            visit_limit: Some(3),
            ..limits()
        },
    };
    assert!(!fixed_groups(
        &mut rules,
        &groups,
        &[],
        config,
        &mut progress
    ));
    assert_eq!(rules.plans, vec![vec![2, 9]]);
    assert_eq!((progress.visited, progress.combinations), (4, 1));
    assert!(!fixed_groups(
        &mut rules,
        &groups,
        &[],
        config,
        &mut progress
    ));
    assert_eq!(progress.visited, 5);
    let rows = rows();
    let mut rules = Rules::new(&rows, 3);
    let mut progress = Progress::default();
    assert!(!equivalent(
        &mut rules,
        &rows,
        &[],
        Limits {
            visit_limit: Some(4),
            ..limits()
        },
        &mut progress
    ));
    assert_eq!(kinds(&rules), vec![vec![0, 0, 0]]);
    assert_eq!(progress.visited, 5);
    assert_eq!(rules.visits.last(), Some(&(3, true)));
}

#[test]
fn penalty_bounds_and_overflow_do_not_change_source_preferences() {
    let mut groups = groups();
    for member in &mut groups[0] {
        member.penalty = 3;
    }
    let mut rules = Rules::new(&groups, 2);
    assert!(fixed_groups(
        &mut rules,
        &groups,
        &[],
        GroupConfig {
            activation_count: 2,
            limits: Limits {
                penalty_ceiling: 3,
                ..limits()
            }
        },
        &mut Progress::default()
    ));
    assert_eq!(rules.plans, vec![vec![2, 9], vec![5, 9]]);
    for member in &mut groups[0] {
        member.penalty = u64::MAX;
    }
    let mut rules = Rules::new(&groups, 2);
    assert!(!fixed_groups(
        &mut rules,
        &groups,
        &[],
        GroupConfig {
            activation_count: 2,
            limits: limits()
        },
        &mut Progress::default()
    ));
    assert_eq!(rules.plans, vec![vec![2, 9], vec![5, 9]]);
    let mut rows = rows();
    for row in &mut rows {
        row[1].penalty = 2;
    }
    let mut rules = Rules::new(&rows, 3);
    assert!(equivalent(
        &mut rules,
        &rows,
        &[],
        Limits {
            penalty_ceiling: 2,
            ..limits()
        },
        &mut Progress::default()
    ));
    assert_eq!(kinds(&rules), vec![vec![0, 0, 0], vec![0, 0, 1]]);
    for row in &mut rows {
        row[1].penalty = u64::MAX;
    }
    let mut rules = Rules::new(&rows, 3);
    assert!(!equivalent(
        &mut rules,
        &rows,
        &[],
        limits(),
        &mut Progress::default()
    ));
}

#[test]
fn malformed_equivalence_or_paid_producers_are_refused_before_search() {
    for variant in 0..6 {
        let mut rows = rows();
        match variant {
            0 => rows[0][0].cost = 1,
            1 => rows[1] = rows[0].clone(),
            2 => {
                rows[1].pop();
            }
            3 => rows[1][1].source = 8,
            4 => rows[1][1].penalty = 1,
            5 => rows[1].clear(),
            _ => unreachable!(),
        }
        let mut rules = Rules::new(&rows, 0);
        let mut progress = Progress::default();
        assert!(!equivalent(&mut rules, &rows, &[], limits(), &mut progress));
        assert_eq!(progress.visited, 0);
        assert_eq!(rules.finished.get(), 0);
    }
    for variant in 0..4 {
        let mut groups = groups();
        match variant {
            0 => groups[0][0].cost = 1,
            1 => groups[1][0].source = groups[0][0].source,
            2 => groups[1][1].penalty = 1,
            3 => groups[1].clear(),
            _ => unreachable!(),
        }
        let mut rules = Rules::new(&groups, 0);
        let mut progress = Progress::default();
        assert!(!fixed_groups(
            &mut rules,
            &groups,
            &[],
            GroupConfig {
                activation_count: 2,
                limits: limits()
            },
            &mut progress
        ));
        assert_eq!(progress.visited, 0);
        assert_eq!(rules.finished.get(), 0);
    }
}

#[test]
fn free_materialization_checks_all_sources_before_payment_and_preserves_floating_units() {
    let mut plan = vec![option(1, 0), option(2, 1)];
    let rules = Rules::new(&[], 0);
    let base = vec![fixture::Unit { source: 9, kind: 3 }];
    let expected = crate::producer_plan::materialize(&rules, &base, &[], &plan);
    rules.paid.set(0);
    assert_eq!(materialize_free(&rules, &base, &[], &plan), expected);
    assert_eq!(rules.paid.get(), 0);
    rules.finished.set(0);
    assert_eq!(materialize_free(&rules, &base, &[1], &plan), None);
    plan[1].cost = 1;
    assert_eq!(materialize_free(&rules, &base, &[], &plan), None);
    plan[1] = plan[0].clone();
    assert_eq!(materialize_free(&rules, &base, &[], &plan), None);
    assert_eq!(rules.finished.get(), 0);
    assert_eq!(
        materialize_free(&rules, &base, &[], &[]),
        Some(base.clone())
    );
    let mut rules = Rules::new(&[], 1);
    assert!(equivalent(
        &mut rules,
        &[],
        &base,
        limits(),
        &mut Progress::default()
    ));
    assert!(fixed_groups(
        &mut rules,
        &[],
        &base,
        GroupConfig {
            activation_count: 0,
            limits: limits()
        },
        &mut Progress::default()
    ));
    assert_eq!(rules.payments, vec![base.clone(), base]);
}
