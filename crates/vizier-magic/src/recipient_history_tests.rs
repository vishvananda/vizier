use super::*;
use crate::recipient::{Position, StreamScope};
use crate::state::{GameInt, HistoryFactKind, HistoryRecipient};
use vizier_core::Hash256;

fn cursor() -> ObservationCursor {
    ObservationCursor::new(
        StreamScope {
            session: [1; 16],
            recipient: PlayerId(1),
            rules: Hash256([2; 32]),
            content: Hash256([3; 32]),
            schema: 1,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap()
}
fn baseline(start: HistoryStart) -> HistoryFlowBaseline {
    HistoryFlowBaseline {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(1),
        players: vec![PlayerId(1), PlayerId(2)],
        capabilities: HistoryCapabilities::ALL,
        start,
    }
}
fn fold(start: HistoryStart) -> RulesHistoryFold {
    RulesHistoryFold::from_baselines(
        cursor(),
        7,
        vec![PlayerId(1), PlayerId(2)],
        vec![baseline(start)],
    )
    .unwrap()
}
fn event(kind: HistoryObservationKind<HistoryReference, HistoryTurnHandle>) -> HistoryRecord {
    HistoryRecord::Observed(StreamHistoryObservation {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(1),
        kind,
    })
}
fn batch(records: Vec<HistoryRecord>) -> HistoryBatch {
    HistoryBatch {
        projection_epoch: 7,
        records,
    }
}
fn header(fold: &RulesHistoryFold, batch: &HistoryBatch) -> ObservationHeader {
    let cursor = fold.cursor().record();
    ObservationHeader::for_payload(cursor.scope, cursor.head, batch).unwrap()
}
fn apply(fold: &mut RulesHistoryFold, records: Vec<HistoryRecord>) {
    let payload = batch(records);
    assert_eq!(fold.apply_batch(header(fold, &payload), &payload), Ok(true));
}
fn damage() -> HistoryRecord {
    event(HistoryObservationKind::Damage {
        source: Some(HistoryReference::Present(10)),
        source_types: 4,
        recipient_types: 0,
        recipient: HistoryRecipient::Player(PlayerId(2)),
        amount: GameInt::new(3),
    })
}
fn facts(fold: &RulesHistoryFold, family: RulesHistoryFamily) -> Vec<StreamHistoryFact> {
    fold.facts_at(fold.position(), HistoryFlowHandle(1), family)
        .unwrap()
        .cloned()
        .collect()
}
fn next_turn() -> HistoryRecord {
    HistoryRecord::Observed(StreamHistoryObservation {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(9),
        kind: HistoryObservationKind::TurnBegan {
            ending: HistoryTurnHandle(1),
            player: PlayerId(1),
        },
    })
}

#[test]
fn what_happened_to_an_object_that_left_is_kept_or_dropped_as_a_valid_fact() {
    use crate::state::Happening;
    let lore = crate::game::saga::LORE_COUNTER;
    for (happening, kept_after) in [
        (Happening::Targeted, false),
        (Happening::Tapped, false),
        (Happening::CountersPut(lore), false),
        (Happening::TargetedBy(PlayerId(2)), false),
        (Happening::TurnedFaceUp, true),
        (Happening::NoncombatDamaged, true),
        (Happening::AttackedPlayer(PlayerId(2)), true),
        (Happening::ExcessDamaged(1), true),
        (
            Happening::CountersPutBy {
                player: PlayerId(1),
                kind: lore,
            },
            true,
        ),
    ] {
        let mut kept = fold(HistoryStart::Game);
        apply(
            &mut kept,
            vec![
                event(HistoryObservationKind::Happened {
                    object: HistoryReference::Present(20),
                    happening,
                }),
                event(HistoryObservationKind::Departed {
                    old: HistoryReference::Present(20),
                    snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(120)),
                }),
            ],
        );
        let given = RulesHistoryFamily::ALL
            .into_iter()
            .flat_map(|family| facts(&kept, family))
            .collect::<Vec<_>>();
        assert_eq!(given.len(), usize::from(kept_after), "{happening:?}");
        assert_eq!(
            kept.reconcile(kept.position(), HistoryFlowHandle(1), &given),
            Ok(HistoryReconciliation::Complete),
            "{happening:?}"
        );
    }
}

#[test]
fn complete_primitive_history_matches_shared_reducer_without_summaries() {
    let records = vec![
        damage(),
        damage(),
        event(HistoryObservationKind::CardsDrawn {
            player: PlayerId(1),
            cards: vec![Some(HistoryReference::Present(20)), None],
        }),
        event(HistoryObservationKind::AbilityCostTapped {
            permanent: Some(HistoryReference::Present(20)),
            source: HistoryReference::Present(10),
        }),
        event(HistoryObservationKind::Departed {
            old: HistoryReference::Present(20),
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(120)),
        }),
        event(HistoryObservationKind::CreatureDied {
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(120)),
            arrivals: vec![HistoryReference::Present(30)],
        }),
        event(HistoryObservationKind::Departed {
            old: HistoryReference::Present(10),
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(110)),
        }),
    ];
    let mut expected = StreamRulesHistory::default();
    for record in &records {
        if let HistoryRecord::Observed(observation) = record {
            expected.observe(observation).unwrap();
        }
    }
    let mut kept = fold(HistoryStart::Game);
    apply(&mut kept, records);
    assert_eq!(
        kept.complete_summary_at(kept.position(), HistoryFlowHandle(1)),
        Some(&expected)
    );
    assert_eq!(facts(&kept, RulesHistoryFamily::Damage).len(), 2);
    let dealt = facts(&kept, RulesHistoryFamily::DamagedThisGame);
    assert!(matches!(
        dealt.as_slice(),
        [StreamHistoryFact {
            kind: HistoryFactKind::DamagedThisGame {
                source: HistoryReference::Snapshot(HistorySnapshotHandle(110)),
                recipient: HistoryRecipient::Player(PlayerId(2)),
            },
            ..
        }]
    ));
    let draws = facts(&kept, RulesHistoryFamily::Drew);
    assert!(
        draws
            .iter()
            .all(|fact| matches!(fact.kind, HistoryFactKind::Drew { card: None, .. }))
    );
    assert_eq!(
        draws
            .iter()
            .filter_map(|fact| match fact.kind {
                HistoryFactKind::Drew { ordinal, .. } => Some(ordinal),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [1, 2]
    );
    apply(&mut kept, vec![next_turn()]);
    assert!(facts(&kept, RulesHistoryFamily::Damage).is_empty());
    assert_eq!(facts(&kept, RulesHistoryFamily::TurnEnded).len(), 1);
}

#[test]
fn unknown_baseline_never_invents_absolute_draw_ordinals_or_game_coverage() {
    let mut kept = fold(HistoryStart::Unknown(HistoryUnknown::AbsentBaseline));
    apply(
        &mut kept,
        vec![
            damage(),
            event(HistoryObservationKind::CardsDrawn {
                player: PlayerId(1),
                cards: vec![None],
            }),
        ],
    );
    assert!(
        kept.complete_summary_at(kept.position(), HistoryFlowHandle(1))
            .is_none()
    );
    assert!(
        kept.facts_at(
            kept.position(),
            HistoryFlowHandle(1),
            RulesHistoryFamily::Drew
        )
        .is_none()
    );
    assert!(kept.checkpoint().flows[0].summary.facts.is_empty());
    apply(&mut kept, vec![next_turn()]);
    for family in RulesHistoryFamily::ALL {
        assert_eq!(
            kept.coverage_at(kept.position(), HistoryFlowHandle(1))
                .unwrap()[family.index()],
            if family.span() == HistorySpan::Turn {
                HistoryCoverage::Complete
            } else {
                HistoryCoverage::Unknown(HistoryUnknown::AbsentBaseline)
            }
        );
    }
    apply(
        &mut kept,
        vec![HistoryRecord::Observed(StreamHistoryObservation {
            flow: HistoryFlowHandle(1),
            turn: HistoryTurnHandle(9),
            kind: HistoryObservationKind::CardsDrawn {
                player: PlayerId(2),
                cards: vec![None],
            },
        })],
    );
    assert!(matches!(
        facts(&kept, RulesHistoryFamily::Drew)[0].kind,
        HistoryFactKind::Drew { ordinal: 1, .. }
    ));
}

#[test]
fn evidence_capabilities_remain_unknown_even_across_complete_delivery_and_turn_start() {
    let mut checkpoint = fold(HistoryStart::Game).checkpoint();
    checkpoint.flows[0].baseline.capabilities =
        HistoryCapabilities::from_bits(1 << RulesHistoryFamily::Drew.index()).unwrap();
    checkpoint.flows[0].coverage = checkpoint.flows[0].baseline.initial_coverage();
    let mut kept = RulesHistoryFold::restore(checkpoint).unwrap();
    apply(&mut kept, vec![damage(), next_turn()]);
    assert!(
        kept.facts_at(
            kept.position(),
            HistoryFlowHandle(1),
            RulesHistoryFamily::Damage
        )
        .is_none()
    );
    assert_eq!(
        kept.coverage_at(kept.position(), HistoryFlowHandle(1))
            .unwrap()[RulesHistoryFamily::Damage.index()],
        HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence)
    );
    assert!(facts(&kept, RulesHistoryFamily::Drew).is_empty());
    assert!(HistoryCapabilities::from_bits(1 << crate::state::RULES_HISTORY_FAMILY_COUNT).is_err());
}

#[test]
fn repeated_delivery_checks_integrity_and_rejects_conflicts_atomically() {
    let mut kept = fold(HistoryStart::Game);
    let payload = batch(vec![damage()]);
    let receipt = header(&kept, &payload);
    assert_eq!(kept.apply_batch(receipt, &payload), Ok(true));
    let before = kept.clone();
    assert_eq!(kept.apply_batch(receipt, &payload), Ok(false));
    let tampered = batch(vec![damage(), damage()]);
    assert_eq!(
        kept.apply_batch(receipt, &tampered),
        Err(HistoryError::Cursor(CursorError::PayloadDigestMismatch))
    );
    let mut conflicting = receipt;
    conflicting.next.digest = Hash256([8; 32]);
    assert_eq!(
        kept.apply_batch(conflicting, &payload),
        Err(HistoryError::Cursor(CursorError::ConflictingDuplicate))
    );
    assert_eq!(kept, before);
}

#[test]
fn gap_epoch_and_recipient_mismatches_cannot_serve_a_new_position() {
    let mut kept = fold(HistoryStart::Game);
    let payload = batch(vec![damage()]);
    let first = header(&kept, &payload);
    let gap = ObservationHeader::for_payload(first.scope, first.next, &payload).unwrap();
    assert_eq!(
        kept.apply_batch(gap, &payload),
        Err(HistoryError::Cursor(CursorError::Gap))
    );
    let absent = HistoryPosition {
        cursor: ObservationCursor::new(first.scope, gap.next).unwrap(),
        projection_epoch: 7,
    };
    assert!(
        kept.complete_summary_at(absent, HistoryFlowHandle(1))
            .is_none()
    );
    let mut wrong_seat = first;
    wrong_seat.scope.recipient = PlayerId(2);
    assert_eq!(
        kept.apply_batch(wrong_seat, &payload),
        Err(HistoryError::Cursor(CursorError::ScopeMismatch))
    );
    assert_eq!(
        kept.apply_batch(
            first,
            &HistoryBatch {
                projection_epoch: 8,
                ..payload
            }
        ),
        Err(HistoryError::Epoch)
    );
    assert_eq!(kept.cursor(), cursor());
    let recovered = fold(HistoryStart::Unknown(HistoryUnknown::MissingSegment));
    assert!(
        recovered
            .facts_at(
                recovered.position(),
                HistoryFlowHandle(1),
                RulesHistoryFamily::Damage
            )
            .is_none()
    );
}

#[test]
fn checkpoint_plus_tail_and_copy_on_write_children_keep_the_parent() {
    let mut parent = fold(HistoryStart::Game);
    apply(&mut parent, vec![damage()]);
    let mut restored = RulesHistoryFold::restore(parent.checkpoint()).unwrap();
    let mut child = parent.clone();
    assert!(Arc::ptr_eq(&parent.flows, &child.flows));
    let payload = batch(vec![damage()]);
    let receipt = header(&parent, &payload);
    child.apply_batch(receipt, &payload).unwrap();
    restored.apply_batch(receipt, &payload).unwrap();
    assert_eq!(child, restored);
    assert_eq!(facts(&parent, RulesHistoryFamily::Damage).len(), 1);
    assert_eq!(facts(&child, RulesHistoryFamily::Damage).len(), 2);
    assert!(!Arc::ptr_eq(&parent.flows, &child.flows));
    let game_parent = &parent.flows[&HistoryFlowHandle(1)].summary.facts;
    let mut unrelated = parent.clone();
    apply(
        &mut unrelated,
        vec![HistoryRecord::FlowOpened(HistoryFlowBaseline {
            flow: HistoryFlowHandle(2),
            ..baseline(HistoryStart::Game)
        })],
    );
    assert!(game_parent.shares_storage(&unrelated.flows[&HistoryFlowHandle(1)].summary.facts));
}

#[test]
fn reconciliation_is_multiset_scoped_and_never_replaces_evidence() {
    let mut kept = fold(HistoryStart::Game);
    apply(&mut kept, vec![damage(), damage()]);
    let before = kept.clone();
    let mut summary: Vec<_> = kept
        .checkpoint()
        .flows
        .remove(0)
        .summary
        .facts
        .iter()
        .cloned()
        .collect();
    summary.reverse();
    assert_eq!(
        kept.reconcile(kept.position(), HistoryFlowHandle(1), &summary),
        Ok(HistoryReconciliation::Complete)
    );
    summary.pop();
    assert_eq!(
        kept.reconcile(kept.position(), HistoryFlowHandle(1), &summary),
        Err(HistoryError::SummaryMismatch(RulesHistoryFamily::Damage))
    );
    assert_eq!(kept, before);
    let partial = fold(HistoryStart::Turn);
    assert_eq!(
        partial.reconcile(partial.position(), HistoryFlowHandle(1), &[]),
        Ok(HistoryReconciliation::Partial)
    );
}

#[test]
fn malformed_or_overbound_inputs_leave_every_field_unchanged() {
    let mut kept = fold(HistoryStart::Game);
    let invalid = vec![
        event(HistoryObservationKind::CreatureDied {
            snapshot: HistoryReference::Present(99),
            arrivals: Vec::new(),
        }),
        event(HistoryObservationKind::CreatureDied {
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(99)),
            arrivals: vec![HistoryReference::Present(30), HistoryReference::Present(30)],
        }),
        event(HistoryObservationKind::CreatureDied {
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(99)),
            arrivals: vec![HistoryReference::Snapshot(HistorySnapshotHandle(98))],
        }),
        event(HistoryObservationKind::CardsDrawn {
            player: PlayerId(9),
            cards: vec![None],
        }),
        event(HistoryObservationKind::Departed {
            old: HistoryReference::Present(0),
            snapshot: HistoryReference::Snapshot(HistorySnapshotHandle(1)),
        }),
    ];
    for last in invalid {
        let before = kept.clone();
        let payload = batch(vec![damage(), last]);
        assert!(kept.apply_batch(header(&kept, &payload), &payload).is_err());
        assert_eq!(kept, before);
    }
    let payload = batch(vec![event(HistoryObservationKind::CardsDrawn {
        player: PlayerId(1),
        cards: vec![None; MAX_HISTORY_RECORDS + 1],
    })]);
    assert_eq!(
        kept.apply_batch(header(&kept, &payload), &payload),
        Err(HistoryError::Bound)
    );
    let payload = batch(vec![damage(); MAX_HISTORY_RECORDS]);
    let before = kept.clone();
    assert_eq!(
        kept.apply_batch(header(&kept, &payload), &payload),
        Err(HistoryError::Bound)
    );
    assert_eq!(
        kept, before,
        "fact expansion must reject without advancing the cursor"
    );
    let mut checkpoint = kept.checkpoint();
    checkpoint.flows.push(checkpoint.flows[0].clone());
    assert_eq!(
        RulesHistoryFold::restore(checkpoint),
        Err(HistoryError::Flow)
    );
}

#[test]
fn checkpoint_rejects_facts_in_unknown_families_and_noncanonical_draws() {
    let mut kept = fold(HistoryStart::Game);
    apply(
        &mut kept,
        vec![
            damage(),
            event(HistoryObservationKind::CardsDrawn {
                player: PlayerId(1),
                cards: vec![None],
            }),
        ],
    );
    let mut checkpoint = kept.checkpoint();
    checkpoint.flows[0].coverage[RulesHistoryFamily::Damage.index()] =
        HistoryCoverage::Unknown(HistoryUnknown::MissingSegment);
    assert_eq!(
        RulesHistoryFold::restore(checkpoint),
        Err(HistoryError::Coverage)
    );
    let mut checkpoint = kept.checkpoint();
    let mut draws: Vec<_> = checkpoint.flows[0].summary.facts.iter().cloned().collect();
    if let HistoryFactKind::Drew { ordinal, .. } = &mut draws.last_mut().unwrap().kind {
        *ordinal = 2;
    }
    checkpoint.flows[0].summary.facts = crate::state::HistoryFacts::from(draws);
    assert_eq!(
        RulesHistoryFold::restore(checkpoint),
        Err(HistoryError::Fact)
    );
}

#[test]
fn canonical_batch_digest_binds_variant_reference_namespace_order_and_epoch() {
    let original = batch(vec![damage(), next_turn()]);
    let scope = cursor().record().scope;
    let previous = cursor().record().head;
    let digest = |batch: &HistoryBatch| {
        ObservationHeader::for_payload(scope, previous, batch)
            .unwrap()
            .next
            .digest
    };
    let answer = digest(&original);
    // Independently encoded with Python hashlib and little-endian struct packing,
    // including the damage-time recipient type byte.
    assert_eq!(
        answer,
        Hash256([
            0x73, 0x70, 0x1c, 0x23, 0xab, 0xc7, 0x76, 0x30, 0x4f, 0x2a, 0xfd, 0x74, 0x2c, 0xdc,
            0x4e, 0x6d, 0xab, 0xd1, 0x2e, 0x30, 0x91, 0xcf, 0xd2, 0x06, 0x0d, 0x3e, 0x7c, 0xd5,
            0xff, 0x74, 0x34, 0xc4,
        ])
    );
    let mut reversed = original.clone();
    reversed.records.reverse();
    assert_ne!(answer, digest(&reversed));
    assert_ne!(
        answer,
        digest(&HistoryBatch {
            projection_epoch: 8,
            ..original.clone()
        })
    );
    let mut alternate = original.clone();
    if let HistoryRecord::Observed(StreamHistoryObservation {
        kind: HistoryObservationKind::Damage { source, .. },
        ..
    }) = &mut alternate.records[0]
    {
        *source = Some(HistoryReference::Snapshot(HistorySnapshotHandle(10)));
    }
    assert_ne!(answer, digest(&alternate));
    assert_ne!(
        hash::family_digest(&[], RulesHistoryFamily::Damage),
        hash::family_digest(&[], RulesHistoryFamily::Died)
    );
}

#[test]
fn a_flow_turn_boundary_expires_only_that_flows_turn_facts() {
    let mut kept = fold(HistoryStart::Game);
    let mut other = damage();
    if let HistoryRecord::Observed(observation) = &mut other {
        observation.flow = HistoryFlowHandle(2);
    }
    apply(
        &mut kept,
        vec![
            HistoryRecord::FlowOpened(HistoryFlowBaseline {
                flow: HistoryFlowHandle(2),
                ..baseline(HistoryStart::Game)
            }),
            damage(),
            other,
        ],
    );
    apply(&mut kept, vec![next_turn()]);
    assert!(facts(&kept, RulesHistoryFamily::Damage).is_empty());
    assert_eq!(
        kept.facts_at(
            kept.position(),
            HistoryFlowHandle(2),
            RulesHistoryFamily::Damage
        )
        .unwrap()
        .count(),
        1
    );
    assert_eq!(facts(&kept, RulesHistoryFamily::DamagedThisGame).len(), 1);
}
