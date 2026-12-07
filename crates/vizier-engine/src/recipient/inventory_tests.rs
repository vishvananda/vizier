use super::*;
use crate::recipient::knowledge::ZoneKnowledgeRecord;
use crate::{SemanticLocation, SemanticRegionHandle};

fn card(index: u32) -> CardDefId {
    CardDefId::from_index(index)
}

fn record(count: u32) -> ZoneKnowledgeRecord {
    ZoneKnowledgeRecord {
        location: SemanticLocation {
            region: SemanticRegionHandle(1),
            container: None,
        },
        count,
        minimum: BTreeMap::new(),
        positions: BTreeMap::new(),
        withdrawn: 0,
    }
}

#[test]
fn unknown_slots_keep_cardinality_and_do_not_have_an_invented_face() {
    let knowledge = ZoneKnowledge::restore(record(40)).unwrap();
    let facts = knowledge
        .partial_inventory(&BTreeMap::new(), &BTreeMap::new())
        .unwrap();
    assert_eq!(facts.count(), 40);
    assert_eq!(
        facts.count_matching(|definition| definition == card(1)),
        CardCountBounds {
            minimum: 0,
            maximum: 40
        }
    );
    assert_eq!(
        facts
            .count_matching(|definition| definition == card(1))
            .exact(),
        None
    );
    assert_eq!(facts.definition_at(0), None);
    assert_eq!(facts.complete_members(), None);
    assert_eq!(facts.complete_order(), None);
}

#[test]
fn exact_membership_does_not_disclose_a_mixed_zones_order() {
    let mut known = record(3);
    known.minimum = BTreeMap::from([(card(1), 2), (card(2), 1)]);
    let facts = ZoneKnowledge::restore(known.clone())
        .unwrap()
        .partial_inventory(&BTreeMap::new(), &BTreeMap::new())
        .unwrap();
    assert_eq!(facts.complete_members(), Some(known.minimum));
    assert_eq!(
        facts
            .count_matching(|definition| definition == card(1))
            .exact(),
        Some(2)
    );
    assert_eq!(facts.definition_at(0), None);
    assert_eq!(facts.complete_order(), None);
}

#[test]
fn equal_copies_have_certain_faces_without_private_positions() {
    let mut known = record(4);
    known.minimum.insert(card(1), 7);
    known.withdrawn = 3;
    let facts = ZoneKnowledge::restore(known)
        .unwrap()
        .partial_inventory(&BTreeMap::new(), &BTreeMap::new())
        .unwrap();
    assert_eq!(facts.complete_order(), Some(vec![card(1); 4]));
    assert_eq!(facts.definition_at(3), Some(card(1)));
    assert_eq!(facts.definition_at(4), None);
}

#[test]
fn joint_withdrawal_budget_retains_a_group_without_guessing_its_members() {
    let mut known = record(2);
    known.minimum = BTreeMap::from([(card(1), 2), (card(2), 2)]);
    known.withdrawn = 2;
    let facts = ZoneKnowledge::restore(known)
        .unwrap()
        .partial_inventory(&BTreeMap::new(), &BTreeMap::new())
        .unwrap();
    assert_eq!(
        facts
            .count_matching(|definition| definition == card(1))
            .exact(),
        None
    );
    assert_eq!(
        facts
            .count_matching(|definition| definition != card(3))
            .exact(),
        Some(2)
    );
    assert_eq!(facts.complete_members(), None);
    assert_eq!(facts.complete_order(), None);
}

#[test]
fn current_facts_are_hard_and_overlapping_copies_are_not_added() {
    let mut known = record(3);
    known.minimum = BTreeMap::from([(card(1), 3), (card(2), 2)]);
    known.withdrawn = 2;
    known.positions.insert(0, card(1));
    let knowledge = ZoneKnowledge::restore(known).unwrap();
    let facts = knowledge
        .partial_inventory(
            &BTreeMap::from([(card(1), 3)]),
            &BTreeMap::from([(1, card(1))]),
        )
        .unwrap();
    assert_eq!(facts.complete_order(), Some(vec![card(1); 3]));
    assert_eq!(
        facts
            .count_matching(|definition| definition == card(2))
            .exact(),
        Some(0)
    );
    let before = knowledge.clone();
    for (members, positions) in [
        (BTreeMap::from([(card(3), 1)]), BTreeMap::new()),
        (BTreeMap::from([(card(1), 0)]), BTreeMap::new()),
        (BTreeMap::from([(card(1), u32::MAX)]), BTreeMap::new()),
        (BTreeMap::new(), BTreeMap::from([(0, card(2))])),
        (BTreeMap::new(), BTreeMap::from([(3, card(1))])),
    ] {
        assert!(knowledge.partial_inventory(&members, &positions).is_err());
        assert_eq!(knowledge, before);
    }
}

fn candidates(count: u32) -> Vec<Vec<CardDefId>> {
    let mut result = vec![Vec::new()];
    for _ in 0..count {
        result = result
            .into_iter()
            .flat_map(|prefix| {
                (1..=3).map(move |definition| {
                    let mut next = prefix.clone();
                    next.push(card(definition));
                    next
                })
            })
            .collect();
    }
    result
}

fn allowed(candidate: &[CardDefId], floors: &BTreeMap<CardDefId, u32>) -> bool {
    floors.iter().all(|(definition, count)| {
        candidate.iter().filter(|card| *card == definition).count() >= *count as usize
    })
}

#[test]
fn inventory_bounds_match_all_small_permitted_assignments() {
    let mut checked = 0;
    for count in 0..=4 {
        let possible = candidates(count);
        for first in 0..=3 {
            for second in 0..=3 {
                for withdrawn in 0..=3 {
                    let mut known = record(count);
                    known.minimum = [(card(1), first), (card(2), second)]
                        .into_iter()
                        .filter(|(_, count)| *count > 0)
                        .collect();
                    known.withdrawn = withdrawn;
                    let Ok(knowledge) = ZoneKnowledge::restore(known) else {
                        continue;
                    };
                    for positioned in 0..=1 {
                        for floor in 0..=count {
                            let positions = if positioned == 1 && count > 0 {
                                BTreeMap::from([(0, card(1))])
                            } else {
                                BTreeMap::new()
                            };
                            let floors = if floor == 0 {
                                BTreeMap::new()
                            } else {
                                BTreeMap::from([(card(2), floor)])
                            };
                            check_assignments(&knowledge, &possible, &floors, &positions);
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 1_000);
}

fn check_assignments(
    knowledge: &ZoneKnowledge,
    possible: &[Vec<CardDefId>],
    floors: &BTreeMap<CardDefId, u32>,
    positions: &BTreeMap<u32, CardDefId>,
) {
    let permitted = possible
        .iter()
        .filter(|candidate| {
            knowledge.permits_order(candidate)
                && allowed(candidate, floors)
                && positions
                    .iter()
                    .all(|(position, card)| candidate[*position as usize] == *card)
        })
        .collect::<Vec<_>>();
    let facts = knowledge.partial_inventory(floors, positions);
    if permitted.is_empty() {
        assert!(facts.is_err());
        return;
    }
    let facts = facts.expect("nonempty support");
    let guaranteed = facts.guaranteed_members();
    for definition in [card(1), card(2)] {
        let counts = permitted
            .iter()
            .map(|candidate| {
                u32::try_from(candidate.iter().filter(|card| **card == definition).count())
                    .expect("bounded candidate")
            })
            .collect::<Vec<_>>();
        assert_eq!(
            facts.count_matching(|card| card == definition),
            CardCountBounds {
                minimum: *counts.iter().min().unwrap(),
                maximum: *counts.iter().max().unwrap(),
            }
        );
        assert_eq!(
            guaranteed.get(&definition).copied().unwrap_or_default(),
            *counts.iter().min().unwrap()
        );
    }
    for position in 0..facts.count() {
        if let Some(definition) = facts.definition_at(position) {
            assert!(
                permitted
                    .iter()
                    .all(|candidate| candidate[position as usize] == definition)
            );
        }
    }
    if let Some(order) = facts.complete_order() {
        assert!(
            permitted
                .iter()
                .all(|candidate| candidate.as_slice() == order.as_slice())
        );
    }
    if let Some(members) = facts.complete_members() {
        for candidate in permitted {
            let mut actual = BTreeMap::new();
            for card in candidate {
                *actual.entry(*card).or_insert(0_u32) += 1;
            }
            assert_eq!(actual, members);
        }
    }
}
