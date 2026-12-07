//! Independent enumeration of labelled hand subsets, not DP recurrences.
use super::*;

fn counts(cards: &[CardDefId]) -> BTreeMap<CardDefId, u32> {
    let mut result = BTreeMap::new();
    for card in cards {
        *result.entry(*card).or_default() += 1;
    }
    result
}

fn oracle(
    library: &ZoneKnowledge,
    hand: &ZoneKnowledge,
    rights: &SemanticHiddenRights,
) -> BTreeMap<State, u128> {
    let labelled = [card(1), card(1), card(2), card(2), card(3)];
    let mut result = BTreeMap::new();
    for mask in 0_u32..32 {
        if mask.count_ones() != hand.record().count {
            continue;
        }
        let (held, remaining): (Vec<_>, Vec<_>) = labelled
            .iter()
            .copied()
            .enumerate()
            .partition(|(index, _)| mask & (1 << index) != 0);
        let held = held.into_iter().map(|(_, card)| card).collect::<Vec<_>>();
        let remaining = remaining
            .into_iter()
            .map(|(_, card)| card)
            .collect::<Vec<_>>();
        if !hand.permits_order(&held)
            || !library.permits_order(&remaining)
            || !super::super::super::grants_fit(rights, &remaining, &held)
        {
            continue;
        }
        let missing = |zone: &ZoneKnowledge, cards: &[CardDefId]| {
            let copies = counts(cards);
            zone.record()
                .minimum
                .iter()
                .map(|(card, count)| count.saturating_sub(copies.get(card).copied().unwrap_or(0)))
                .sum()
        };
        let state = State {
            hand: hand.record().count,
            hand_missing: missing(hand, &held),
            library_missing: missing(library, &remaining),
        };
        *result.entry(state).or_default() += 1;
    }
    result
}

#[test]
fn exact_terminal_masses_match_enumerated_labelled_subsets() {
    let pool = BTreeMap::from([(card(1), 2), (card(2), 2), (card(3), 1)]);
    let mut checked = 0;
    for held in 0..=5 {
        for memory in [vec![], vec![(1, 2)], vec![(1, 2), (2, 2)], vec![(9, 1)]] {
            for missing in 0..=4 {
                for hand_missing in 0..=2 {
                    let make = |count, minimum, withdrawn| {
                        ZoneKnowledge::restore(ZoneKnowledgeRecord {
                            location: zone(0, &[], 0).record().location,
                            count,
                            minimum,
                            positions: BTreeMap::new(),
                            withdrawn,
                        })
                    };
                    let Ok(library) = make(
                        5 - held,
                        memory.iter().map(|(id, n)| (card(*id), *n)).collect(),
                        missing,
                    ) else {
                        continue;
                    };
                    let Ok(hand) = make(held, BTreeMap::from([(card(2), 1)]), hand_missing) else {
                        continue;
                    };
                    for required in 0..=1 {
                        let rights = SemanticHiddenRights {
                            hand_members: if required == 0 {
                                BTreeMap::new()
                            } else {
                                BTreeMap::from([(card(3), 1)])
                            },
                            ..SemanticHiddenRights::default()
                        };
                        let expected = oracle(&library, &hand, &rights);
                        let mut work = 10_000;
                        assert_eq!(
                            super::super::support::hidden_zone_allocation_support(
                                &pool, &library, &hand, &rights, &mut work
                            )
                            .unwrap(),
                            !expected.is_empty()
                        );
                        assert!(work < 10_000);
                        for seed in 0..4 {
                            let sampled = sample(&pool, &library, &hand, &rights, &mut rng(seed));
                            if expected.is_empty() {
                                assert!(matches!(
                                    sampled,
                                    Err(SimulationError::IncompleteKnowledge
                                        | SimulationError::InvalidObservation)
                                ));
                            } else {
                                let (cards, held) = sampled.unwrap();
                                assert!(library.permits_order(&cards));
                                assert!(hand.permits_order(&held));
                                assert!(super::super::super::grants_fit(&rights, &cards, &held));
                                let mut reunited = held;
                                reunited.extend(cards);
                                assert_eq!(counts(&reunited), pool);
                            }
                        }
                        let actual = Prepared::new(&pool, library.record(), hand.record(), &rights)
                            .and_then(|prepared| prepared.count_layers());
                        match actual {
                            Ok(layers) => {
                                let masses = layers
                                    .last()
                                    .unwrap()
                                    .iter()
                                    .filter(|(state, _)| state.hand == held)
                                    .map(|(state, count)| (*state, count.as_u128().unwrap()))
                                    .collect::<BTreeMap<_, _>>();
                                assert_eq!(masses, expected);
                            }
                            Err(
                                SimulationError::IncompleteKnowledge
                                | SimulationError::InvalidObservation,
                            ) => assert!(expected.is_empty()),
                            Err(other) => panic!("unexpected error {other:?}"),
                        }
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 300, "{checked} admitted combinations");
}
