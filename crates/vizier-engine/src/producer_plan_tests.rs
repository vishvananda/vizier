use super::*;

#[derive(Clone)]
struct Producer {
    source: u8,
    cost: usize,
    output: Vec<u8>,
    penalty: u64,
}
struct Rules {
    sources: Vec<u8>,
    options: Vec<Producer>,
    needed: usize,
    candidates: Vec<(Vec<u8>, Vec<u8>)>,
    visits: Vec<(usize, bool)>,
    stop_first: bool,
    /// The most units that one activation makes, when the rules state it.
    best_output: Option<usize>,
}
impl ProductionRules for Rules {
    type Source = u8;
    type Activation = Producer;
    type Unit = u8;
    type Payment = Vec<u8>;
    fn source(&self, item: &Producer) -> u8 {
        item.source
    }
    fn pay_activation(&self, item: &Producer, pool: &[u8]) -> Option<Vec<u8>> {
        pool.get(item.cost..).map(<[u8]>::to_vec)
    }
    fn produced<'a>(&self, item: &'a Producer) -> &'a [u8] {
        &item.output
    }
    fn finish(&self, pool: &[u8]) -> Option<Vec<u8>> {
        (pool.len() >= self.needed).then(|| pool.to_vec())
    }
}
impl SearchRules for Rules {
    fn sources(&self) -> &[u8] {
        &self.sources
    }
    fn options(&self, source: &u8) -> Vec<Producer> {
        self.options
            .iter()
            .filter(|item| item.source == *source)
            .cloned()
            .collect()
    }
    fn penalty(&self, item: &Producer) -> u64 {
        item.penalty
    }
    fn may_finish(&self, pool: &[u8], remaining: usize) -> bool {
        self.best_output
            .is_none_or(|best| pool.len() + best * remaining >= self.needed)
    }
    fn candidate(&mut self, chosen: &[Producer], payment: Vec<u8>) {
        self.candidates
            .push((chosen.iter().map(|item| item.source).collect(), payment));
    }
    fn stop(&self) -> bool {
        self.stop_first && !self.candidates.is_empty()
    }
    fn visit(&mut self, depth: usize, exhausted: bool) {
        self.visits.push((depth, exhausted));
    }
}
fn rules() -> Rules {
    Rules {
        sources: vec![1, 2, 3],
        options: vec![
            Producer {
                source: 1,
                cost: 1,
                output: vec![1, 1],
                penalty: 0,
            },
            Producer {
                source: 2,
                cost: 0,
                output: vec![2],
                penalty: 0,
            },
            Producer {
                source: 3,
                cost: 0,
                output: vec![3],
                penalty: 2,
            },
        ],
        needed: 2,
        candidates: Vec::new(),
        visits: Vec::new(),
        stop_first: false,
        best_output: None,
    }
}
fn config() -> SearchConfig {
    SearchConfig {
        activation_count: 2,
        order_sensitive: true,
        penalty_ceiling: 0,
        visit_limit: Some(100),
    }
}
#[test]
fn activation_costs_precede_output_and_order_sensitive_plans_can_use_later_sources_first() {
    let mut rules = rules();
    assert!(search(&mut rules, config(), &[], &[]));
    assert_eq!(rules.candidates, vec![(vec![2, 1], vec![1, 1])]);
    assert_eq!(
        materialize(
            &rules,
            &[],
            &[],
            &[rules.options[1].clone(), rules.options[0].clone()]
        ),
        Some(vec![1, 1])
    );
    assert_eq!(materialize(&rules, &[], &[], &rules.options[..2]), None);
    rules.candidates.clear();
    assert!(search(
        &mut rules,
        SearchConfig {
            order_sensitive: false,
            ..config()
        },
        &[],
        &[]
    ));
    assert!(rules.candidates.is_empty());
}
#[test]
fn selected_and_repeated_sources_cannot_produce_twice_and_failure_leaves_inputs_unchanged() {
    let mut rules = rules();
    let base = vec![7];
    assert_eq!(materialize(&rules, &base, &[2], &rules.options[1..2]), None);
    assert_eq!(
        materialize(
            &rules,
            &base,
            &[],
            &[rules.options[1].clone(), rules.options[1].clone()]
        ),
        None
    );
    assert!(search(&mut rules, config(), &[2], &base));
    assert!(rules.candidates.is_empty());
    assert_eq!(base, vec![7]);
}
#[test]
fn limits_refuse_partial_searches_and_penalty_overflow_instead_of_returning_candidates() {
    let mut rules = rules();
    let config = SearchConfig {
        penalty_ceiling: u64::MAX,
        ..config()
    };
    assert!(!search(
        &mut rules,
        SearchConfig {
            visit_limit: Some(0),
            ..config
        },
        &[],
        &[]
    ));
    assert_eq!(rules.visits, vec![(0, true)]);
    rules.options[0].cost = 0;
    assert!(!search(
        &mut rules,
        SearchConfig {
            visit_limit: Some(3),
            order_sensitive: false,
            ..config
        },
        &[],
        &[]
    ));
    assert_eq!(rules.candidates.len(), 1);
    rules.candidates.clear();
    rules.options[0].cost = 1;
    rules.options[1].penalty = u64::MAX;
    rules.options[0].penalty = 1;
    assert!(!search(&mut rules, config, &[], &[]));
    rules.options[1].penalty = 0;
    rules.options[0].penalty = 0;
    rules.stop_first = true;
    assert!(search(&mut rules, config, &[], &[]));
    assert_eq!(rules.candidates.len(), 1);
}
#[test]
fn zero_producer_plan_spends_floating_pool_and_unordered_search_keeps_source_order() {
    let mut rules = rules();
    assert_eq!(materialize(&rules, &[8, 9], &[], &[]), Some(vec![8, 9]));
    assert!(search(
        &mut rules,
        SearchConfig {
            activation_count: 0,
            ..config()
        },
        &[],
        &[8, 9]
    ));
    assert_eq!(rules.candidates, vec![(vec![], vec![8, 9])]);
    rules.candidates.clear();
    rules.options[0].cost = 0;
    assert!(search(
        &mut rules,
        SearchConfig {
            order_sensitive: false,
            penalty_ceiling: 2,
            ..config()
        },
        &[],
        &[]
    ));
    assert_eq!(
        rules
            .candidates
            .iter()
            .map(|(plan, _)| plan.clone())
            .collect::<Vec<_>>(),
        vec![vec![1, 2], vec![1, 3], vec![2, 3]]
    );
}

fn search(rules: &mut Rules, config: SearchConfig, excluded: &[u8], pool: &[u8]) -> bool {
    super::search(rules, config, excluded, pool, &mut 0)
}

#[test]
fn visit_budget_is_shared_across_candidate_counts() {
    let mut rules = rules();
    let mut visited = 0;
    let config = SearchConfig {
        activation_count: 0,
        visit_limit: Some(1),
        ..config()
    };
    assert!(super::search(&mut rules, config, &[], &[], &mut visited));
    assert_eq!(visited, 1);
    assert!(!super::search(
        &mut rules,
        config,
        &[],
        &[1, 2],
        &mut visited
    ));
    assert_eq!(visited, 2);
    assert!(rules.candidates.is_empty());
}
#[test]
fn a_branch_that_cannot_finish_is_left_without_losing_a_plan() {
    let free = |needed, best_output| {
        let mut rules = rules();
        rules.options[0].cost = 0;
        rules.options[2].penalty = 0;
        rules.needed = needed;
        rules.best_output = best_output;
        assert!(search(&mut rules, config(), &[], &[]));
        (rules.candidates, rules.visits.len())
    };
    let (all, visited) = free(3, None);
    let (bounded, fewer) = free(3, Some(2));
    assert_eq!(all, bounded);
    assert_eq!(all.len(), 4);
    assert!(fewer <= visited);
    // Two activations make at most four units, so no branch starts.
    assert_eq!(free(5, None), (Vec::new(), visited));
    assert_eq!(free(5, Some(2)), (Vec::new(), 1));
}
