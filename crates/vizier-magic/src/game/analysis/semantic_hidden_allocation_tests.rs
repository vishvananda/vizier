use super::*;
use crate::{SemanticLocation, SemanticRegionHandle};

#[path = "semantic_hidden_allocation_oracle_tests.rs"]
mod oracle;

fn card(index: u32) -> CardDefId {
    CardDefId::from_index(index)
}

fn zone(count: u32, minimum: &[(u32, u32)], missing: u32) -> ZoneKnowledge {
    ZoneKnowledge::restore(ZoneKnowledgeRecord {
        location: SemanticLocation {
            region: SemanticRegionHandle(1),
            container: None,
        },
        count,
        minimum: minimum
            .iter()
            .map(|(definition, count)| (card(*definition), *count))
            .collect(),
        positions: BTreeMap::new(),
        withdrawn: missing,
    })
    .unwrap()
}

fn rng(seed: u8) -> DeterministicRng {
    DeterministicRng::new_domain(b"hidden-allocation-test", &[], [seed; 32], 0)
}

fn total(prepared: &Prepared) -> u128 {
    prepared
        .count_layers()
        .unwrap()
        .last()
        .unwrap()
        .iter()
        .filter(|(state, _)| state.hand == prepared.hand_count)
        .map(|(_, count)| count.as_u128().unwrap())
        .sum()
}

#[test]
fn duplicate_copies_use_labelled_subset_weights_not_uniform_compositions() {
    let library = zone(2, &[], 0);
    let hand = zone(1, &[], 0);
    let pool = BTreeMap::from([(card(1), 2), (card(2), 1)]);
    let prepared = Prepared::new(
        &pool,
        library.record(),
        hand.record(),
        &SemanticHiddenRights::default(),
    )
    .unwrap();
    assert_eq!(total(&prepared), 3);
    let last = prepared.count_layers().unwrap().pop().unwrap();
    assert_eq!(
        last[&State {
            hand: 1,
            ..State::default()
        }]
            .as_u128(),
        Some(3)
    );
    // The first identity contributes two labelled choices, the second one.
    assert_eq!(prepared.splits[0].weights[1].as_u128(), Some(2));
    assert_eq!(prepared.splits[1].weights[1].as_u128(), Some(1));
    let mut first = 0;
    for seed in 0_u8..240 {
        let (_, held) = sample(
            &pool,
            &library,
            &hand,
            &SemanticHiddenRights::default(),
            &mut rng(seed),
        )
        .unwrap();
        first += usize::from(held[0] == card(1));
    }
    assert!(
        (130..190).contains(&first),
        "labelled 2:1 allocation: {first}"
    );
}

#[test]
fn a_withdrawal_budget_is_shared_across_definitions_not_per_card() {
    let library = zone(3, &[(1, 2), (2, 2)], 1);
    let hand = zone(1, &[], 0);
    let feasible = BTreeMap::from([(card(1), 2), (card(2), 2)]);
    let prepared = Prepared::new(
        &feasible,
        library.record(),
        hand.record(),
        &SemanticHiddenRights::default(),
    )
    .unwrap();
    assert_eq!(total(&prepared), 4);
    let impossible = BTreeMap::from([(card(1), 1), (card(2), 1), (card(3), 2)]);
    assert!(matches!(
        sample(
            &impossible,
            &library,
            &hand,
            &SemanticHiddenRights::default(),
            &mut rng(2)
        ),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn current_rights_remain_hard_after_prior_undisclosed_departures() {
    let library = zone(1, &[(1, 1)], 1);
    let hand = zone(1, &[(2, 1)], 1);
    let pool = BTreeMap::from([(card(1), 1), (card(2), 1)]);
    let rights = SemanticHiddenRights {
        library_members: BTreeMap::from([(card(1), 1)]),
        hand_members: BTreeMap::from([(card(2), 1)]),
        ..SemanticHiddenRights::default()
    };
    for seed in 0..32 {
        assert_eq!(
            sample(&pool, &library, &hand, &rights, &mut rng(seed)).unwrap(),
            (vec![card(1)], vec![card(2)])
        );
    }
}

#[test]
fn fixed_positions_and_unpositioned_rights_need_distinct_copies() {
    let library = zone(3, &[], 0);
    let hand = zone(1, &[], 0);
    let pool = BTreeMap::from([(card(1), 2), (card(2), 2)]);
    let rights = SemanticHiddenRights {
        library_positions: BTreeMap::from([(0, card(1))]),
        library_members: BTreeMap::from([(card(1), 1)]),
        ..SemanticHiddenRights::default()
    };
    let prepared = Prepared::new(&pool, library.record(), hand.record(), &rights).unwrap();
    assert_eq!(total(&prepared), 2);
    for seed in 0..32 {
        let (cards, held) = sample(&pool, &library, &hand, &rights, &mut rng(seed)).unwrap();
        assert_eq!(cards[0], card(1));
        assert_eq!(
            cards
                .iter()
                .filter(|card| **card == crate::DefinitionId::from_index(1))
                .count(),
            2
        );
        assert_eq!(held, vec![card(2)]);
    }
}

#[test]
fn departed_identities_absent_from_the_pool_consume_the_shared_budget() {
    let library = zone(1, &[(9, 1), (8, 1)], 2);
    let hand = zone(1, &[], 0);
    let pool = BTreeMap::from([(card(1), 1), (card(2), 1)]);
    let prepared = Prepared::new(
        &pool,
        library.record(),
        hand.record(),
        &SemanticHiddenRights::default(),
    )
    .unwrap();
    assert_eq!(total(&prepared), 2);
    let not_enough = zone(1, &[(9, 1), (8, 1)], 1);
    assert!(matches!(
        sample(
            &pool,
            &not_enough,
            &hand,
            &SemanticHiddenRights::default(),
            &mut rng(3)
        ),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn bounded_work_rejects_explosive_conditioning_without_relaxing_memory() {
    let pool = (1..=256).map(|index| (card(index), 2)).collect();
    let members = (1..=256).map(|index| (index, 1)).collect::<Vec<_>>();
    let library = zone(256, &members, 128);
    let hand = zone(256, &members, 128);
    let prepared = Prepared::new(
        &pool,
        library.record(),
        hand.record(),
        &SemanticHiddenRights::default(),
    )
    .unwrap();
    assert!(matches!(
        prepared.count_layers(),
        Err(SimulationError::WorkBudget)
    ));
    let oversized = BTreeMap::from([(card(1), MAX_CARDS + 1)]);
    assert!(matches!(
        sample(
            &oversized,
            &zone(1, &[], 0),
            &zone(1, &[], 0),
            &SemanticHiddenRights::default(),
            &mut rng(1)
        ),
        Err(SimulationError::WorkBudget)
    ));
}

#[test]
fn measure_sixty_card_root_allocations() {
    let pool = (1..=20).map(|index| (card(index), 3)).collect();
    let hand = zone(7, &[], 0);
    for (label, library) in [
        ("unconstrained", zone(53, &[], 0)),
        ("remembered", zone(53, &[(1, 3), (2, 3), (3, 3)], 2)),
    ] {
        let start = std::time::Instant::now();
        let mut random = rng(15);
        for _ in 0..1000 {
            let (cards, held) = sample(
                &pool,
                &library,
                &hand,
                &SemanticHiddenRights::default(),
                &mut random,
            )
            .unwrap();
            assert!(library.permits_order(&cards));
            assert!(hand.permits_order(&held));
        }
        eprintln!(
            "root-allocation {label}: 1000 worlds in {:?}",
            start.elapsed()
        );
    }
}

#[test]
fn support_work_is_shared_and_exhaustion_is_not_an_impossible_allocation() {
    let pool = BTreeMap::from([(card(1), 2), (card(2), 2)]);
    let library = zone(3, &[(1, 2), (2, 2)], 1);
    let hand = zone(1, &[], 0);
    let rights = SemanticHiddenRights::default();
    assert_eq!(
        support::hidden_zone_allocation_support(&pool, &library, &hand, &rights, &mut 0),
        Err(SimulationError::WorkBudget)
    );
    let mut work = 1000;
    assert!(
        support::hidden_zone_allocation_support(&pool, &library, &hand, &rights, &mut work)
            .unwrap()
    );
    let spent = 1000 - work;
    assert!(spent > 0);
    assert!(
        support::hidden_zone_allocation_support(&pool, &library, &hand, &rights, &mut work)
            .unwrap()
    );
    assert_eq!(work, 1000 - 2 * spent);
    assert_eq!(
        support::hidden_zone_allocation_support(&pool, &library, &hand, &rights, &mut (spent - 1)),
        Err(SimulationError::WorkBudget)
    );
}
