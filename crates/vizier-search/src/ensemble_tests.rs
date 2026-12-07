use super::*;

#[test]
fn belief_search_compares_each_action_across_every_world() {
    let worlds = [
        position(vec![
            node(1, 0, &[1, 2]),
            node(2, 100, &[]),
            node(2, 40, &[]),
        ]),
        position(vec![
            node(1, 0, &[1, 2]),
            node(2, -100, &[]),
            node(2, 40, &[]),
        ]),
    ];
    let result = belief_minimax(
        &worlds,
        &Evaluator,
        PlayerId(1),
        SearchLimits {
            max_depth: 1,
            ..SearchLimits::default()
        },
    )
    .unwrap();
    assert_eq!(result.action, Some(2));
    assert_eq!(result.candidates[0].score_sum, 0);
    assert_eq!(result.candidates[1].score_sum, 80);
    assert_eq!(result.candidates[0].worst, SearchScore::heuristic(-100));
    assert_eq!(result.candidates[0].best, SearchScore::heuristic(100));
    assert_eq!(result.samples, 2);
    assert_eq!(result.completed_depth, 1);
}

#[test]
fn belief_search_discards_an_incomplete_horizon_for_every_world() {
    let worlds = [horizon_tree(), horizon_tree()];
    let limits = SearchLimits {
        max_rules_work: 3,
        ..SearchLimits::default()
    };
    let result = belief_minimax(&worlds, &Evaluator, PlayerId(1), limits).unwrap();
    assert_eq!(result.completed_depth, 1);
    assert_eq!(result.action, Some(1));
    assert_eq!(result.candidates[0].score_sum, 16);
    assert!(result.interrupted);
    assert!(result.stats.rules_work <= 2 * limits.max_rules_work);
    assert!(result.stats.nodes <= 2 * limits.max_nodes);
}

#[test]
fn belief_search_rejects_worlds_with_different_root_information_or_actions() {
    let mut other = horizon_tree();
    other.current = 1;
    assert!(matches!(
        belief_minimax(
            &[horizon_tree(), other],
            &Evaluator,
            PlayerId(1),
            SearchLimits::default()
        ),
        Err(SearchError::InformationMismatch)
    ));
    let different = position(vec![node(1, 0, &[1]), node(2, 1, &[])]);
    assert!(matches!(
        belief_minimax(
            &[horizon_tree(), different],
            &Evaluator,
            PlayerId(1),
            SearchLimits::default()
        ),
        Err(SearchError::ActionSetMismatch)
    ));
}

fn exhaustive(position: &Position, depth: u16, perspective: PlayerId) -> SearchScore {
    if let Some(score) = position.terminal_score(perspective) {
        return score;
    }
    if depth == 0 {
        return Evaluator.evaluate(&position.observe(perspective), perspective);
    }
    let values = position.nodes[position.current]
        .children
        .iter()
        .map(|&child| {
            exhaustive(
                &Position {
                    current: child,
                    ..position.clone()
                },
                depth - 1,
                perspective,
            )
        });
    if position.actor() == perspective {
        values.max().unwrap()
    } else {
        values.min().unwrap()
    }
}

/// Random layered DAGs: every node sits at one ply, so a transposition is
/// always met at the same remaining depth and the fixed-horizon exhaustive
/// value is the reference. A node met at two plies would legitimately keep
/// its proven value across them, which [`proven_values_hold_at_any_depth`]
/// covers.
#[test]
fn cached_alpha_beta_matches_exhaustive_dags_with_consecutive_actors() {
    for seed in 0..128_u64 {
        let mut draw = seed + 1;
        let mut next = || {
            draw = draw.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            draw >> 32
        };
        let nodes = (0..24)
            .map(|index| {
                let actor = u32::try_from(next() % 2 + 1).unwrap();
                let value = i32::try_from(next() % 200).unwrap() - 100;
                let children = if index >= 20 {
                    Vec::new()
                } else {
                    let next_layer = (index / 4 + 1) * 4;
                    [next(), next(), next()]
                        .into_iter()
                        .map(|value| next_layer + usize::try_from(value).unwrap() % 4)
                        .collect()
                };
                Node {
                    actor,
                    value,
                    children,
                }
            })
            .collect();
        let root = position(nodes);
        let expected = exhaustive(&root, 5, PlayerId(1));
        for table_entries in [0, 1, 128] {
            let actual = minimax(
                &root,
                &Evaluator,
                PlayerId(1),
                SearchLimits {
                    max_depth: 5,
                    table_entries,
                    ..SearchLimits::default()
                },
            )
            .unwrap();
            assert_eq!(actual.completed_depth, 5);
            assert_eq!(actual.score, Some(expected), "seed {seed}");
        }
    }
}

/// A subtree of terminal leaves has one exact value however deep the search
/// that reaches it. Node 1 is met at ply one, where it is searched to its
/// terminal leaf and proved, and again at ply two under node 3, where the
/// table answers with that value instead of a horizon evaluation of node 2.
#[test]
fn proven_values_hold_at_any_depth() {
    let node = |actor, value, children| Node {
        actor,
        value,
        children,
    };
    let nodes = vec![
        node(2, 0, vec![1, 3]),
        node(1, 0, vec![2]),
        node(2, 0, vec![4]),
        node(1, 0, vec![1, 5]),
        node(1, 90, Vec::new()),
        node(1, 10, Vec::new()),
    ];
    let root = position(nodes);
    let search = |table_entries| {
        minimax(
            &root,
            &Evaluator,
            PlayerId(1),
            SearchLimits {
                max_depth: 3,
                table_entries,
                ..SearchLimits::default()
            },
        )
        .unwrap()
    };
    let cached = search(128);
    assert_eq!(cached.completed_depth, 3);
    assert_eq!(cached.score, Some(SearchScore::heuristic(90)));
    // Without the table, node 1 under node 3 stops at node 2's horizon
    // evaluation of 0, so node 3 is worth 10 and the minimizing root takes it.
    assert_eq!(search(0).score, Some(SearchScore::heuristic(10)));
}

#[test]
fn a_tie_at_the_horizon_goes_to_the_step_that_leaves_the_actor_best_off_now() {
    // Both root actions come to the same leaf value; the first in order
    // spends something on the way (its own position is worth less) and
    // the second keeps it. The horizon cannot tell them apart, so what
    // each step leaves now decides, whatever the order.
    let world = position(vec![
        node(1, 0, &[1, 2]),
        node(2, -5, &[3]),
        node(2, 0, &[4]),
        node(1, 10, &[]),
        node(1, 10, &[]),
    ]);
    let limits = SearchLimits {
        max_depth: 2,
        ..SearchLimits::default()
    };
    let result = belief_minimax(
        std::slice::from_ref(&world),
        &Evaluator,
        PlayerId(1),
        limits,
    )
    .unwrap();
    assert_eq!(values(&result), vec![(1, 10), (2, 10)]);
    assert_eq!(result.action, Some(2));
    // A strictly better horizon still wins whatever its first step spends.
    let better = position(vec![
        node(1, 0, &[1, 2]),
        node(2, -5, &[3]),
        node(2, 0, &[4]),
        node(1, 11, &[]),
        node(1, 10, &[]),
    ]);
    let result = belief_minimax(&[better], &Evaluator, PlayerId(1), limits).unwrap();
    assert_eq!(result.action, Some(1));
}

fn values(report: &BeliefSearchReport<usize>) -> Vec<(usize, i64)> {
    report
        .candidates
        .iter()
        .map(|entry| (entry.action, entry.score_sum))
        .collect()
}

#[test]
fn a_static_choice_reads_each_step_in_every_world() {
    let worlds = [
        position(vec![
            node(1, 0, &[1, 2]),
            node(2, 100, &[]),
            node(2, 40, &[]),
        ]),
        position(vec![
            node(1, 0, &[1, 2]),
            node(2, -100, &[]),
            node(2, 40, &[]),
        ]),
    ];
    // One world's best step is the other's worst; summed, the steady one wins.
    assert_eq!(
        static_belief_choice(&worlds, &Evaluator, PlayerId(1), 10, &[1, 2]),
        Some(2)
    );
    // A step that does not replay within the work allowed has no value.
    let costly = worlds.clone().map(|world| Position { work: 20, ..world });
    assert_eq!(
        static_belief_choice(&costly, &Evaluator, PlayerId(1), 10, &[1, 2]),
        None
    );
}
