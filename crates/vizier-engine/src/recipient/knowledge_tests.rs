use super::*;
use crate::recipient::{
    CURSOR_SCHEMA, CursorUpdate, ObservationCursor, ObservationHeader, Position, StreamScope,
};
use vizier_core::{Hash256, PlayerId};

fn location() -> crate::SemanticLocation {
    crate::SemanticLocation {
        region: crate::SemanticRegionHandle(1),
        container: None,
    }
}

fn card(index: u32) -> CardDefId {
    CardDefId::from_index(index)
}

#[test]
fn inserted_group_members_preserve_positions_and_reject_invalid_counts_atomically() {
    let mut knowledge = ZoneKnowledge::new(location(), 1).unwrap();
    knowledge
        .apply(KnowledgeChange::Position {
            position: 0,
            definition: card(1),
        })
        .unwrap();
    for _ in 0..2 {
        knowledge
            .apply(KnowledgeChange::Insert {
                position: 0,
                disclosed: None,
            })
            .unwrap();
    }
    knowledge
        .apply(KnowledgeChange::InsertedMembers {
            definition: card(2),
            count: 2,
        })
        .unwrap();
    assert_eq!(knowledge.record().count, 3);
    assert_eq!(knowledge.known_at(2), Some(card(1)));
    assert!(knowledge.permits_order(&[card(2), card(2), card(1)]));
    assert!(!knowledge.permits_order(&[card(2), card(3), card(1)]));
    for count in [0, 1, u32::MAX] {
        let before = knowledge.clone();
        assert!(
            knowledge
                .apply(KnowledgeChange::InsertedMembers {
                    definition: card(2),
                    count
                })
                .is_err()
        );
        assert_eq!(knowledge, before);
    }
    let digest = |count| {
        let mut hash = CanonicalHasher::new(b"test");
        hash.value(&KnowledgeChange::InsertedMembers {
            definition: card(2),
            count,
        });
        hash.finish()
    };
    assert_ne!(digest(1), digest(2));
    let mut older = ZoneKnowledge::restore(ZoneKnowledgeRecord {
        location: location(),
        count: 1,
        minimum: BTreeMap::from([(card(1), MAX_ZONE_KNOWLEDGE_CARDS)]),
        positions: BTreeMap::new(),
        withdrawn: MAX_ZONE_KNOWLEDGE_CARDS - 1,
    })
    .unwrap();
    older
        .apply(KnowledgeChange::Insert {
            position: 0,
            disclosed: None,
        })
        .unwrap();
    older
        .apply(KnowledgeChange::InsertedMembers {
            definition: card(1),
            count: 1,
        })
        .unwrap();
    assert_eq!(
        older.record().minimum[&card(1)],
        MAX_ZONE_KNOWLEDGE_CARDS + 1
    );
    assert!(older.permits_order(&[card(1), card(1)]));
}

#[test]
fn candidates_obey_counts_and_positions_before_and_after_shuffle() {
    let mut knowledge = ZoneKnowledge::new(location(), 3).unwrap();
    knowledge
        .apply(KnowledgeChange::Membership {
            definition: card(1),
            minimum: 2,
        })
        .unwrap();
    knowledge
        .apply(KnowledgeChange::Position {
            position: 0,
            definition: card(2),
        })
        .unwrap();
    let before = knowledge.clone();
    // Exhaust all 27 ordered candidates, including repeated and unknown cards.
    for a in 1..=3 {
        for b in 1..=3 {
            for c in 1..=3 {
                let candidate = [card(a), card(b), card(c)];
                assert_eq!(knowledge.permits_order(&candidate), [a, b, c] == [2, 1, 1]);
            }
        }
    }
    assert_eq!(knowledge, before);
    knowledge.apply(KnowledgeChange::RandomizeOrder).unwrap();
    for a in 1..=3 {
        for b in 1..=3 {
            for c in 1..=3 {
                let mut sorted = [a, b, c];
                sorted.sort_unstable();
                assert_eq!(
                    knowledge.permits_order(&[card(a), card(b), card(c)]),
                    sorted == [1, 1, 2]
                );
            }
        }
    }
    for candidate in [vec![], vec![card(1); 2], vec![card(1); 4]] {
        assert!(!knowledge.permits_order(&candidate));
    }
}

#[test]
fn count_only_candidates_and_lower_bounds_do_not_invent_a_decklist() {
    assert!(
        ZoneKnowledge::new(location(), 0)
            .unwrap()
            .permits_order(&[])
    );
    let mut knowledge = ZoneKnowledge::new(location(), 3).unwrap();
    assert!(knowledge.permits_order(&[card(99); 3]));
    knowledge
        .apply(KnowledgeChange::Membership {
            definition: card(1),
            minimum: 1,
        })
        .unwrap();
    assert!(knowledge.permits_order(&[card(1), card(99), card(99)]));
    assert!(knowledge.permits_order(&[card(1); 3]));
    assert!(!knowledge.permits_order(&[card(99); 3]));
    let maximum = ZoneKnowledge::new(location(), MAX_ZONE_KNOWLEDGE_CARDS).unwrap();
    assert!(maximum.permits_order(&vec![card(1); MAX_ZONE_KNOWLEDGE_CARDS as usize]));
    assert!(!maximum.permits_order(&vec![card(1); MAX_ZONE_KNOWLEDGE_CARDS as usize + 1]));
}

#[test]
fn shuffle_preserves_membership_and_forgets_positions() {
    let mut knowledge = ZoneKnowledge::new(location(), 4).unwrap();
    for (position, index) in [(0, 1), (1, 1), (2, 2)] {
        knowledge
            .apply(KnowledgeChange::Position {
                position,
                definition: card(index),
            })
            .unwrap();
    }
    assert_eq!(
        knowledge.record().minimum,
        BTreeMap::from([(card(1), 2), (card(2), 1)])
    );
    let restored = ZoneKnowledge::restore(knowledge.record().clone()).unwrap();
    assert_eq!(knowledge, restored);
    knowledge.apply(KnowledgeChange::RandomizeOrder).unwrap();
    assert!(knowledge.record().positions.is_empty());
    assert_eq!(knowledge.record().minimum, restored.record().minimum);
    knowledge
        .apply(KnowledgeChange::Position {
            position: 3,
            definition: card(1),
        })
        .unwrap();
    assert_eq!(
        knowledge.record().minimum[&card(1)],
        2,
        "re-observing one of the known cards is not another copy"
    );
}

#[test]
fn contradictions_and_bad_checkpoints_do_not_silently_weaken_facts() {
    let mut knowledge = ZoneKnowledge::new(location(), 2).unwrap();
    knowledge
        .apply(KnowledgeChange::Membership {
            definition: card(1),
            minimum: 2,
        })
        .unwrap();
    let before = knowledge.clone();
    for change in [
        KnowledgeChange::Position {
            position: 0,
            definition: card(2),
        },
        KnowledgeChange::Position {
            position: 2,
            definition: card(1),
        },
        KnowledgeChange::Membership {
            definition: card(2),
            minimum: u32::MAX,
        },
        KnowledgeChange::Membership {
            definition: card(2),
            minimum: 0,
        },
    ] {
        assert!(knowledge.apply(change).is_err());
        assert_eq!(knowledge, before);
    }
    let mut invalid = before.record().clone();
    invalid.positions.insert(0, card(2));
    assert_eq!(
        ZoneKnowledge::restore(invalid),
        Err(KnowledgeError::Contradiction)
    );
    assert_eq!(
        ZoneKnowledge::new(location(), MAX_ZONE_KNOWLEDGE_CARDS + 1),
        Err(KnowledgeError::Capacity)
    );
    assert!(ZoneKnowledge::new(location(), MAX_ZONE_KNOWLEDGE_CARDS).is_ok());
    assert!(ZoneKnowledge::new(location(), 0).is_ok());
}

#[test]
fn typed_knowledge_replay_with_cursor_preserves_checkpoint_state() {
    let scope = StreamScope {
        session: [1; 16],
        recipient: PlayerId(1),
        rules: Hash256([2; 32]),
        content: Hash256([3; 32]),
        schema: CURSOR_SCHEMA,
    };
    let mut cursor = ObservationCursor::new(
        scope,
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut state = ZoneKnowledge::new(location(), 3).unwrap();
    let changes = [
        KnowledgeChange::Membership {
            definition: card(1),
            minimum: 2,
        },
        KnowledgeChange::Position {
            position: 0,
            definition: card(1),
        },
        KnowledgeChange::ConcealedChosenOrder,
    ];
    for change in changes {
        let observation = ZoneKnowledgeObservation {
            location: location(),
            change,
        };
        let header =
            ObservationHeader::for_payload(scope, cursor.record().head, &observation).unwrap();
        assert!(
            state
                .apply_record(&mut cursor, header, observation)
                .unwrap()
        );
        assert!(
            !state
                .apply_record(&mut cursor, header, observation)
                .unwrap()
        );
        state = ZoneKnowledge::restore(state.record().clone()).unwrap();
        cursor = ObservationCursor::restore(cursor.record()).unwrap();
        assert_eq!(
            cursor.check_payload(header, &observation),
            Ok(CursorUpdate::Duplicate)
        );
    }
    let before = (state.clone(), cursor);
    let invalid = ZoneKnowledgeObservation {
        location: location(),
        change: KnowledgeChange::Membership {
            definition: card(2),
            minimum: 2,
        },
    };
    let bad_header = ObservationHeader::for_payload(scope, cursor.record().head, &invalid).unwrap();
    assert!(
        state
            .apply_record(&mut cursor, bad_header, invalid)
            .is_err()
    );
    assert_eq!((state.clone(), cursor), before);
    let wrong_zone = ZoneKnowledgeObservation {
        location: crate::SemanticLocation {
            region: crate::SemanticRegionHandle(2),
            container: None,
        },
        ..invalid
    };
    let bad_header =
        ObservationHeader::for_payload(scope, cursor.record().head, &wrong_zone).unwrap();
    assert!(
        state
            .apply_record(&mut cursor, bad_header, wrong_zone)
            .is_err()
    );
    assert_eq!((state.clone(), cursor), before);
    let random = ObservationHeader::for_payload(
        scope,
        cursor.record().head,
        &KnowledgeChange::RandomizeOrder,
    )
    .unwrap();
    let chosen = ObservationHeader::for_payload(
        scope,
        cursor.record().head,
        &KnowledgeChange::ConcealedChosenOrder,
    )
    .unwrap();
    assert_ne!(random.next.digest, chosen.next.digest);
    assert!(state.record().positions.is_empty());
    assert_eq!(state.record().minimum[&card(1)], 2);
}

#[test]
fn hidden_withdrawal_keeps_alternatives_until_attributed() {
    let mut knowledge = ZoneKnowledge::new(location(), 3).unwrap();
    knowledge
        .apply(KnowledgeChange::Membership {
            definition: card(1),
            minimum: 1,
        })
        .unwrap();
    // An undisclosed draw may have taken the remembered card.
    knowledge
        .apply(KnowledgeChange::Withdraw {
            position: 0,
            disclosed: None,
        })
        .unwrap();
    assert_eq!(knowledge.record().withdrawn, 1);
    assert!(knowledge.permits_order(&[card(9), card(9)]));
    assert!(knowledge.permits_order(&[card(1), card(9)]));

    // Revealing that it was another card restores the remembered member.
    let mut other = knowledge.clone();
    other
        .apply(KnowledgeChange::AttributeWithdrawn {
            definition: card(2),
        })
        .unwrap();
    assert!(!other.permits_order(&[card(9), card(9)]));
    assert!(other.permits_order(&[card(9), card(1)]));
    // Revealing that it was the remembered card leaves nothing to require.
    knowledge
        .apply(KnowledgeChange::AttributeWithdrawn {
            definition: card(1),
        })
        .unwrap();
    assert!(knowledge.record().minimum.is_empty());
    assert_eq!(
        knowledge.apply(KnowledgeChange::AttributeWithdrawn {
            definition: card(1),
        }),
        Err(KnowledgeError::Contradiction)
    );
}

#[test]
fn known_positions_identify_withdrawals_and_shift_with_insertions() {
    let mut knowledge = ZoneKnowledge::new(location(), 3).unwrap();
    for (position, index) in [(0, 1), (2, 2)] {
        knowledge
            .apply(KnowledgeChange::Position {
                position,
                definition: card(index),
            })
            .unwrap();
    }
    // Drawing a known top card needs no disclosure and costs no alternative.
    knowledge
        .apply(KnowledgeChange::Withdraw {
            position: 0,
            disclosed: None,
        })
        .unwrap();
    assert_eq!(knowledge.record().withdrawn, 0);
    assert_eq!(knowledge.record().positions, BTreeMap::from([(1, card(2))]));
    assert_eq!(
        knowledge.apply(KnowledgeChange::Withdraw {
            position: 1,
            disclosed: Some(card(3)),
        }),
        Err(KnowledgeError::Contradiction)
    );
    knowledge
        .apply(KnowledgeChange::Insert {
            position: 0,
            disclosed: Some(card(4)),
        })
        .unwrap();
    assert_eq!(
        knowledge.record().positions,
        BTreeMap::from([(0, card(4)), (2, card(2))])
    );
    knowledge
        .apply(KnowledgeChange::ForgetRange {
            start: 0,
            len: 2,
            randomized: false,
        })
        .unwrap();
    assert_eq!(knowledge.record().positions, BTreeMap::from([(2, card(2))]));
    assert_eq!(knowledge.record().minimum[&card(4)], 1);
}

#[test]
fn a_fully_remembered_zone_rejects_an_unremembered_withdrawal() {
    let mut knowledge = ZoneKnowledge::new(location(), 2).unwrap();
    knowledge
        .apply(KnowledgeChange::Membership {
            definition: card(1),
            minimum: 2,
        })
        .unwrap();
    let before = knowledge.clone();
    assert_eq!(
        knowledge.apply(KnowledgeChange::Withdraw {
            position: 1,
            disclosed: Some(card(2)),
        }),
        Err(KnowledgeError::Contradiction)
    );
    assert_eq!(
        knowledge, before,
        "a rejected change leaves the zone unchanged"
    );
}

#[test]
fn unpositioned_movements_preserve_membership_without_using_old_positions() {
    let mut base = ZoneKnowledge::new(location(), 3).unwrap();
    for (position, index) in [(0, 1), (1, 2), (2, 1)] {
        base.apply(KnowledgeChange::Position {
            position,
            definition: card(index),
        })
        .unwrap();
    }
    let mut hidden = base.clone();
    hidden
        .apply(KnowledgeChange::WithdrawUnpositioned { disclosed: None })
        .unwrap();
    assert!(hidden.record().positions.is_empty());
    assert_eq!(hidden.record().withdrawn, 1);
    assert_eq!(hidden.record().minimum, base.record().minimum);
    for a in 1..=3 {
        for b in 1..=3 {
            assert_eq!(
                hidden.permits_order(&[card(a), card(b)]),
                matches!((a, b), (1, 1 | 2) | (2, 1))
            );
        }
    }
    let mut visible = base.clone();
    visible
        .apply(KnowledgeChange::WithdrawUnpositioned {
            disclosed: Some(card(2)),
        })
        .unwrap();
    assert!(visible.record().positions.is_empty());
    assert_eq!(visible.record().withdrawn, 0);
    assert!(visible.permits_order(&[card(1); 2]));
    assert!(!visible.permits_order(&[card(1), card(2)]));
    for disclosed in [None, Some(card(3))] {
        let mut inserted = base.clone();
        inserted
            .apply(KnowledgeChange::InsertUnpositioned { disclosed })
            .unwrap();
        assert_eq!(inserted.record().count, 4);
        assert!(inserted.record().positions.is_empty());
        assert!(inserted.permits_order(&[card(1), card(2), card(1), card(3)]));
        assert_eq!(
            inserted.record().minimum.get(&card(3)),
            disclosed.as_ref().map(|_| &1)
        );
        assert_eq!(
            ZoneKnowledge::restore(inserted.record().clone()).unwrap(),
            inserted
        );
    }
}

#[test]
fn invalid_unpositioned_movements_are_atomic() {
    let mut empty = ZoneKnowledge::new(location(), 0).unwrap();
    let before = empty.clone();
    assert_eq!(
        empty.apply(KnowledgeChange::WithdrawUnpositioned { disclosed: None }),
        Err(KnowledgeError::InvalidPosition)
    );
    assert_eq!(empty, before);
    let mut full = ZoneKnowledge::new(location(), MAX_ZONE_KNOWLEDGE_CARDS).unwrap();
    let before = full.clone();
    assert_eq!(
        full.apply(KnowledgeChange::InsertUnpositioned { disclosed: None }),
        Err(KnowledgeError::Capacity)
    );
    assert_eq!(full, before);
    let mut known = ZoneKnowledge::new(location(), 1).unwrap();
    known
        .apply(KnowledgeChange::Position {
            position: 0,
            definition: card(1),
        })
        .unwrap();
    let before = known.clone();
    assert_eq!(
        known.apply(KnowledgeChange::WithdrawUnpositioned {
            disclosed: Some(card(2))
        }),
        Err(KnowledgeError::Contradiction)
    );
    assert_eq!(known, before);
}

fn len32(length: usize) -> u32 {
    u32::try_from(length).expect("small zone")
}

/// Deterministic generator for the soundness sweep.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, bound: u32) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(bound.max(1))) as u32
    }
}

#[test]
fn every_operation_keeps_the_true_zone_permitted() {
    for seed in 0..200 {
        let mut rng = Lcg(seed);
        let mut truth = (0..rng.below(6) + 2)
            .map(|_| card(rng.below(4) + 1))
            .collect::<Vec<_>>();
        let mut knowledge = ZoneKnowledge::new(location(), len32(truth.len())).unwrap();
        // Identities of undisclosed withdrawals, revealed later in any order.
        let mut hidden = Vec::new();
        for _ in 0..40 {
            let count = len32(truth.len());
            let change = match rng.below(10) {
                0 if count > 0 => {
                    let position = rng.below(count);
                    KnowledgeChange::Position {
                        position,
                        definition: truth[position as usize],
                    }
                }
                1 if count > 0 => {
                    let definition = truth[rng.below(count) as usize];
                    let present = truth.iter().filter(|value| **value == definition).count();
                    KnowledgeChange::Membership {
                        definition,
                        minimum: rng.below(len32(present)) + 1,
                    }
                }
                2 if count > 0 => {
                    let position = rng.below(count);
                    let removed = truth.remove(position as usize);
                    let disclosed = (rng.below(2) == 0).then_some(removed);
                    if disclosed.is_none() {
                        hidden.push(removed);
                    }
                    KnowledgeChange::Withdraw {
                        position,
                        disclosed,
                    }
                }
                3 if count < 12 => {
                    let position = rng.below(count + 1);
                    let inserted = card(rng.below(4) + 1);
                    truth.insert(position as usize, inserted);
                    KnowledgeChange::Insert {
                        position,
                        disclosed: (rng.below(2) == 0).then_some(inserted),
                    }
                }
                4 if count > 1 => {
                    let start = rng.below(count - 1);
                    let len = rng.below(count - start) + 1;
                    truth[start as usize..(start + len) as usize].rotate_left(1);
                    KnowledgeChange::ForgetRange {
                        start,
                        len,
                        randomized: rng.below(2) == 0,
                    }
                }
                5 => {
                    truth.reverse();
                    KnowledgeChange::RandomizeOrder
                }
                6 if !hidden.is_empty() => KnowledgeChange::AttributeWithdrawn {
                    definition: hidden.remove(rng.below(len32(hidden.len())) as usize),
                },
                7 if count > 0 => {
                    let removed = truth.remove(rng.below(count) as usize);
                    let disclosed = (rng.below(2) == 0).then_some(removed);
                    if disclosed.is_none() {
                        hidden.push(removed);
                    }
                    KnowledgeChange::WithdrawUnpositioned { disclosed }
                }
                8 if count < 12 => {
                    let inserted = card(rng.below(4) + 1);
                    truth.insert(rng.below(count + 1) as usize, inserted);
                    KnowledgeChange::InsertUnpositioned {
                        disclosed: (rng.below(2) == 0).then_some(inserted),
                    }
                }
                _ => continue,
            };
            // A withdrawal from a known position discloses itself.
            if let KnowledgeChange::Withdraw {
                position,
                disclosed: None,
            } = change
                && knowledge.record().positions.contains_key(&position)
            {
                hidden.pop();
            }
            knowledge
                .apply(change)
                .unwrap_or_else(|error| panic!("seed {seed}: {change:?}: {error:?}"));
            assert!(
                knowledge.permits_order(&truth),
                "seed {seed}: {change:?} excluded the true zone"
            );
        }
    }
}

#[test]
fn attributions_keep_the_true_library_permitted() {
    let library_location = location();
    let hand_location = crate::SemanticLocation {
        region: crate::SemanticRegionHandle(2),
        container: None,
    };
    for seed in 0..300 {
        let mut rng = Lcg(seed + 1_000);
        let mut truth = (0..rng.below(8) + 4)
            .map(|_| card(rng.below(3) + 1))
            .collect::<Vec<_>>();
        let mut library = ZoneKnowledge::new(library_location, len32(truth.len())).unwrap();
        for definition in 1..=3 {
            let present = truth
                .iter()
                .filter(|value| **value == card(definition))
                .count();
            if present > 0 && rng.below(2) == 0 {
                library
                    .apply(KnowledgeChange::Membership {
                        definition: card(definition),
                        minimum: rng.below(len32(present)) + 1,
                    })
                    .unwrap();
            }
        }
        if !truth.is_empty() && rng.below(2) == 0 {
            library
                .apply(KnowledgeChange::Position {
                    position: 0,
                    definition: truth[0],
                })
                .unwrap();
        }
        // The hand starts with cards of unobserved origin.
        let mut hand = (0..rng.below(3))
            .map(|_| card(rng.below(3) + 1))
            .collect::<Vec<_>>();
        let mut hand_knowledge = ZoneKnowledge::new(hand_location, len32(hand.len())).unwrap();
        let mut lineage = HiddenLineage::new(len32(hand.len()));
        for _ in 0..30 {
            match rng.below(4) {
                0 if !truth.is_empty() => {
                    let drawn = truth.remove(0);
                    let known = library.known_at(0);
                    library
                        .apply(KnowledgeChange::Withdraw {
                            position: 0,
                            disclosed: None,
                        })
                        .unwrap();
                    hand.push(drawn);
                    apply_unordered(
                        &mut hand_knowledge,
                        &mut lineage,
                        KnowledgeChange::Enter { disclosed: known },
                        known.is_none().then_some(library_location),
                    )
                    .unwrap();
                }
                1 => {
                    let entered = card(rng.below(3) + 1);
                    hand.push(entered);
                    let disclosed = (rng.below(2) == 0).then_some(entered);
                    apply_unordered(
                        &mut hand_knowledge,
                        &mut lineage,
                        KnowledgeChange::Enter { disclosed },
                        None,
                    )
                    .unwrap();
                }
                2 | 3 if !hand.is_empty() => {
                    let left = hand.remove(rng.below(len32(hand.len())) as usize);
                    let disclosed = (rng.below(4) != 0).then_some(left);
                    if let Some(attribution) = apply_unordered(
                        &mut hand_knowledge,
                        &mut lineage,
                        KnowledgeChange::Leave { disclosed },
                        None,
                    )
                    .unwrap()
                    {
                        assert_eq!(attribution.library, library_location);
                        library
                            .apply(KnowledgeChange::AttributeWithdrawn {
                                definition: attribution.definition,
                            })
                            .unwrap_or_else(|error| panic!("seed {seed}: {error:?}"));
                    }
                }
                _ => continue,
            }
            assert!(
                library.permits_order(&truth),
                "seed {seed}: the true library was excluded"
            );
            assert_eq!(hand_knowledge.record().count, len32(hand.len()));
        }
    }
}
