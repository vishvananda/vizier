use std::sync::Arc;

use super::*;

type Evidence = HistoryObservation<u32, u32, u32>;
type History = RulesHistory<u32, u32, u32>;

fn event(kind: HistoryObservationKind<u32, u32>) -> Evidence {
    HistoryObservation {
        flow: 1,
        turn: 1,
        kind,
    }
}

fn damage(source: u32, recipient: HistoryRecipient<u32>) -> Evidence {
    event(HistoryObservationKind::Damage {
        source: Some(source),
        source_types: 4,
        recipient_types: 0,
        recipient,
        amount: GameInt::new(3),
    })
}

#[test]
fn primitive_damage_retains_event_time_types_and_deduplicates_game_facts() {
    let mut history = History::default();
    let hit = damage(10, HistoryRecipient::Player(PlayerId(2)));
    history.observe(&hit).expect("first damage");
    history.observe(&hit).expect("another occurrence");
    assert_eq!(history.facts.len(), 3, "two turn hits, one game fact");
    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 10,
            snapshot: 110,
        }))
        .expect("source leaves");
    assert_eq!(history.facts.len(), 3);
    assert_eq!(history.facts.iter().filter(|fact| matches!(fact.kind,
        HistoryFactKind::Damage { source: Some(110), source_types: 4, amount, .. } if amount == GameInt::new(3)
    )).count(), 2);
    history
        .observe(&damage(11, HistoryRecipient::Player(PlayerId(2))))
        .expect("returned physical card has a new incarnation");
    assert!(history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::DamagedThisGame { source: 11, .. }
    )));
    assert!(!history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::DamagedThisGame { source: 10, .. }
    )));
    assert!(history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::DamagedThisGame { source: 110, .. }
    )));
}

#[test]
fn departure_shares_snapshot_and_forgetting_policies_across_reference_types() {
    let mut history = History::default();
    history
        .observe(&damage(10, HistoryRecipient::Object(20)))
        .expect("damage");
    history
        .observe(&event(HistoryObservationKind::AbilityCostTapped {
            permanent: Some(20),
            source: 10,
        }))
        .expect("tap cost");
    history
        .observe(&event(HistoryObservationKind::CardsDrawn {
            player: PlayerId(1),
            cards: vec![Some(20)],
        }))
        .expect("draw");
    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 20,
            snapshot: 120,
        }))
        .expect("damaged object departs");
    history
        .observe(&event(HistoryObservationKind::CreatureDied {
            snapshot: 120,
            arrivals: vec![30, 31],
        }))
        .expect("death");
    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 30,
            snapshot: 130,
        }))
        .expect("one graveyard arrival departs");
    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 10,
            snapshot: 110,
        }))
        .expect("ability source departs");
    assert_eq!(history.facts.len(), 4);
    assert!(history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::Damage {
            source: Some(110),
            recipient: HistoryRecipient::Object(120),
            ..
        }
    )));
    assert!(history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::TappedForAbility {
            permanent: None,
            source: 110
        }
    )));
    assert!(history.facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::Drew {
            card: None,
            ordinal: 1,
            ..
        }
    )));
    assert!(history.facts.iter().any(|fact| matches!(&fact.kind,
                HistoryFactKind::Died { creature: 120, arrivals } if arrivals == &[31])));
}

#[test]
fn draw_ordinals_include_redacted_and_departed_cards_without_hidden_linkage() {
    let mut history = History::default();
    history
        .observe(&event(HistoryObservationKind::CardsDrawn {
            player: PlayerId(1),
            cards: vec![Some(10), None, Some(11)],
        }))
        .expect("ordered multi-draw occurrence");
    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 11,
            snapshot: 111,
        }))
        .expect("last draw leaves hand");
    let draws = history
        .facts
        .iter()
        .filter_map(|fact| match fact.kind {
            HistoryFactKind::Drew { card, ordinal, .. } => Some((ordinal, card)),
            HistoryFactKind::Damage { .. }
            | HistoryFactKind::DamagedThisGame { .. }
            | HistoryFactKind::FriendlyTargeted { .. }
            | HistoryFactKind::Happened { .. }
            | HistoryFactKind::PermanentAcquired { .. }
            | HistoryFactKind::Died { .. }
            | HistoryFactKind::LifeGained { .. }
            | HistoryFactKind::NonlandPermanentEntered { .. }
            | HistoryFactKind::PermanentLeft { .. }
            | HistoryFactKind::Discarded { .. }
            | HistoryFactKind::NonlandPermanentLeft
            | HistoryFactKind::SpellWarped
            | HistoryFactKind::Moved { .. }
            | HistoryFactKind::Paired { .. }
            | HistoryFactKind::Tallied { .. }
            | HistoryFactKind::TappedForAbility { .. }
            | HistoryFactKind::TurnEnded { .. } => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(draws, [(1, Some(10)), (2, None), (3, None)]);
}

#[test]
fn turn_expiry_keeps_other_flows_and_replaces_each_players_last_completed_turn() {
    crate::state::history_mayhem_tests::discard_fact_expires_on_departure_or_new_turn_and_never_follows_a_successor();
    let mut history = History::default();
    history
        .observe(&damage(10, HistoryRecipient::Player(PlayerId(2))))
        .expect("root damage");
    let mut other_flow = damage(20, HistoryRecipient::Player(PlayerId(2)));
    other_flow.flow = 2;
    history.observe(&other_flow).expect("enclosing flow damage");
    for (ending, turn, player) in [
        (1, 2, PlayerId(1)),
        (2, 3, PlayerId(2)),
        (3, 4, PlayerId(1)),
    ] {
        history
            .observe(&Evidence {
                flow: 1,
                turn,
                kind: HistoryObservationKind::TurnBegan { ending, player },
            })
            .expect("next, extra or skipped turn follows actual flow transition");
    }
    assert!(
        !history
            .facts
            .iter()
            .any(|fact| fact.flow == 1 && fact.span == HistorySpan::Turn)
    );
    assert!(
        history
            .facts
            .iter()
            .any(|fact| fact.flow == 2 && fact.span == HistorySpan::Turn)
    );
    let completed = history
        .facts
        .iter()
        .filter_map(|fact| match fact.kind {
            HistoryFactKind::TurnEnded { player } => Some((fact.turn, player)),
            HistoryFactKind::Damage { .. }
            | HistoryFactKind::DamagedThisGame { .. }
            | HistoryFactKind::FriendlyTargeted { .. }
            | HistoryFactKind::Happened { .. }
            | HistoryFactKind::PermanentAcquired { .. }
            | HistoryFactKind::Died { .. }
            | HistoryFactKind::LifeGained { .. }
            | HistoryFactKind::NonlandPermanentEntered { .. }
            | HistoryFactKind::PermanentLeft { .. }
            | HistoryFactKind::Discarded { .. }
            | HistoryFactKind::NonlandPermanentLeft
            | HistoryFactKind::SpellWarped
            | HistoryFactKind::Drew { .. }
            | HistoryFactKind::Moved { .. }
            | HistoryFactKind::Paired { .. }
            | HistoryFactKind::Tallied { .. }
            | HistoryFactKind::TappedForAbility { .. } => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(completed, [(2, PlayerId(2)), (3, PlayerId(1))]);
    assert_eq!(
        history
            .facts
            .iter()
            .filter(|fact| fact.span == HistorySpan::Game)
            .count(),
        4
    );
}

#[test]
fn rollout_children_share_unchanged_summaries_and_preserve_the_parent() {
    let mut parent = History::default();
    parent
        .observe(&damage(10, HistoryRecipient::Player(PlayerId(2))))
        .expect("baseline");
    let mut child = parent.clone();
    assert!(Arc::ptr_eq(&parent.facts, &child.facts));
    child
        .observe(&event(HistoryObservationKind::Departed {
            old: 99,
            snapshot: 199,
        }))
        .expect("unrelated departure");
    assert!(Arc::ptr_eq(&parent.facts, &child.facts));
    child
        .observe(&damage(11, HistoryRecipient::Player(PlayerId(2))))
        .expect("child delta");
    assert!(!Arc::ptr_eq(&parent.facts, &child.facts));
    assert_eq!(parent.facts.len(), 2);
    assert_eq!(child.facts.len(), 4);
}

#[test]
fn invalid_evidence_leaves_the_summary_unchanged() {
    let mut history = History::default();
    history
        .observe(&damage(10, HistoryRecipient::Player(PlayerId(2))))
        .expect("baseline");
    let before = history.clone();
    let invalid = [
        (
            HistoryObservationKind::Damage {
                source: None,
                source_types: 0,
                recipient_types: 0,
                recipient: HistoryRecipient::Player(PlayerId(1)),
                amount: GameInt::ZERO,
            },
            HistoryObservationError::NonpositiveDamage,
        ),
        (
            HistoryObservationKind::LifeGained {
                player: PlayerId(1),
                amount: GameInt::ZERO,
            },
            HistoryObservationError::NonpositiveLifeGain,
        ),
        (
            HistoryObservationKind::TurnBegan {
                ending: 1,
                player: PlayerId(1),
            },
            HistoryObservationError::UnchangedTurn,
        ),
        (
            HistoryObservationKind::Departed {
                old: 10,
                snapshot: 10,
            },
            HistoryObservationError::UnchangedIncarnation,
        ),
    ];
    for (kind, error) in invalid {
        assert_eq!(history.observe(&event(kind)), Err(error));
        assert_eq!(history, before);
        assert!(Arc::ptr_eq(&history.facts, &before.facts));
    }
}

#[test]
fn primitive_mapping_preserves_payloads_and_rejects_missing_bindings() {
    let cases = [
        (
            HistoryObservationKind::Damage {
                source: Some(10),
                source_types: 4,
                recipient_types: 0,
                recipient: HistoryRecipient::Object(20),
                amount: GameInt::new(3),
            },
            HistoryObservationKind::Damage {
                source: Some(110),
                source_types: 4,
                recipient_types: 0,
                recipient: HistoryRecipient::Object(120),
                amount: GameInt::new(3),
            },
        ),
        (
            HistoryObservationKind::CreatureDied {
                snapshot: 10,
                arrivals: vec![20],
            },
            HistoryObservationKind::CreatureDied {
                snapshot: 110,
                arrivals: vec![120],
            },
        ),
        (
            HistoryObservationKind::CardsDrawn {
                player: PlayerId(2),
                cards: vec![Some(10), None, Some(20)],
            },
            HistoryObservationKind::CardsDrawn {
                player: PlayerId(2),
                cards: vec![Some(110), None, Some(120)],
            },
        ),
        (
            HistoryObservationKind::AbilityCostTapped {
                permanent: Some(20),
                source: 10,
            },
            HistoryObservationKind::AbilityCostTapped {
                permanent: Some(120),
                source: 110,
            },
        ),
        (
            HistoryObservationKind::TurnBegan {
                ending: 2,
                player: PlayerId(2),
            },
            HistoryObservationKind::TurnBegan {
                ending: 1002,
                player: PlayerId(2),
            },
        ),
        (
            HistoryObservationKind::Departed {
                old: 10,
                snapshot: 20,
            },
            HistoryObservationKind::Departed {
                old: 110,
                snapshot: 120,
            },
        ),
    ];
    for (original, expected) in cases {
        let observation = event(original);
        let before = observation.clone();
        let mapped = observation
            .try_map(
                |object| Ok::<_, ()>(object + 100),
                |turn| Ok(turn + 1000),
                |flow| Ok(flow + 2000),
            )
            .unwrap();
        assert_eq!(
            mapped,
            Evidence {
                flow: 2001,
                turn: 1001,
                kind: expected
            }
        );
        assert_eq!(observation, before);
    }
    let observation = damage(10, HistoryRecipient::Object(20));
    assert_eq!(
        observation.try_map(
            |_| Err::<u32, _>("reference"),
            |turn| Ok(*turn),
            |flow| Ok(*flow)
        ),
        Err("reference")
    );
    assert_eq!(
        observation.try_map(
            |object| Ok(*object),
            |_| Err::<u32, _>("turn"),
            |flow| Ok(*flow)
        ),
        Err("turn")
    );
    assert_eq!(
        observation.try_map(
            |object| Ok(*object),
            |turn| Ok(*turn),
            |_| Err::<u32, _>("flow")
        ),
        Err("flow")
    );
}

#[test]
fn acquisition_is_turn_and_incarnation_scoped() {
    let mut history = History::default();
    let acquired = |controller| {
        event(HistoryObservationKind::PermanentAcquired {
            permanent: 10,
            controller: PlayerId(controller),
        })
    };
    for actor in [1, 2, 1] {
        history.observe(&acquired(actor)).unwrap();
    }
    assert_eq!(history.facts.len(), 2);

    history
        .observe(&event(HistoryObservationKind::Departed {
            old: 10,
            snapshot: 110,
        }))
        .unwrap();
    history
        .observe(&event(HistoryObservationKind::PermanentAcquired {
            permanent: 11,
            controller: PlayerId(2),
        }))
        .unwrap();
    let has = |history: &History, permanent, player| {
        history.facts.iter().any(|fact| {
            fact.kind
                == HistoryFactKind::PermanentAcquired {
                    permanent,
                    controller: PlayerId(player),
                }
        })
    };
    assert!(has(&history, 110, 1));
    assert!(has(&history, 110, 2));
    assert!(has(&history, 11, 2));
    assert!(!has(&history, 11, 1));
    assert!(!has(&history, 10, 1));

    history
        .observe(&HistoryObservation {
            flow: 1,
            turn: 2,
            kind: HistoryObservationKind::TurnBegan {
                ending: 1,
                player: PlayerId(1),
            },
        })
        .unwrap();
    assert!(!has(&history, 110, 1));
    assert!(!has(&history, 11, 2));
}
