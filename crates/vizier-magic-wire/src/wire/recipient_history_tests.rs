#[path = "recipient_history_void_tests.rs"]
mod void;

use super::*;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::recipient::history::{
    HistoryCapabilities, HistoryFlowBaseline, HistoryFlowHandle, HistoryRecord, HistoryReference,
    HistorySnapshotHandle, HistoryStart, HistoryTurnHandle,
};
use vizier_magic::recipient::{ObservationCursor, Position, StreamScope};
use vizier_magic::state::{
    GameInt, HistoryFactKind, HistoryObservation, HistoryObservationKind, HistoryRecipient,
    RulesHistoryFamily,
};

fn baseline(start: HistoryStart, capabilities: HistoryCapabilities) -> HistoryFlowBaseline {
    HistoryFlowBaseline {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(1),
        players: vec![PlayerId(1), PlayerId(2)],
        capabilities,
        start,
    }
}

fn fold(pack: &CardPack, recipient: u32) -> RulesHistoryFold {
    fold_from(
        pack,
        recipient,
        HistoryStart::Game,
        HistoryCapabilities::ALL,
    )
}

fn fold_from(
    pack: &CardPack,
    recipient: u32,
    start: HistoryStart,
    capabilities: HistoryCapabilities,
) -> RulesHistoryFold {
    RulesHistoryFold::from_baselines(
        ObservationCursor::new(
            StreamScope {
                session: [7; 16],
                recipient: PlayerId(recipient),
                rules: pack.ruleset().hash(),
                content: pack.canonical_hash(),
                schema: 1,
            },
            Position {
                sequence: 0,
                digest: Hash256([8; 32]),
            },
        )
        .expect("cursor"),
        7,
        vec![PlayerId(1), PlayerId(2)],
        vec![baseline(start, capabilities)],
    )
    .expect("fold")
}

fn observed(
    turn: u64,
    kind: HistoryObservationKind<HistoryReference, HistoryTurnHandle>,
) -> HistoryRecord {
    HistoryRecord::Observed(HistoryObservation {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(turn),
        kind,
    })
}

#[test]
fn life_gain_evidence_has_an_amount_and_rejects_retired_or_invalid_payloads() {
    use vizier_magic::state::{HistoryFact, HistorySpan};
    assert_eq!(
        wire::HistoryLifeGain {
            player: 2,
            amount: 3
        }
        .encode_to_vec(),
        [8, 2, 16, 6]
    );
    assert_eq!(
        decode_canonical::<wire::HistoryLifeGain>(&[8, 2, 16, 6, 24, 1]),
        Err(Error::Noncanonical)
    );
    assert_eq!(
        version(RECIPIENT_HISTORY_CODEC_VERSION - 1),
        Err(Error::UnsupportedVersion)
    );
    assert_eq!(version(3), Err(Error::UnsupportedVersion));
    assert!(version(RECIPIENT_HISTORY_CODEC_VERSION).is_ok());
    let record = observed(
        1,
        HistoryObservationKind::LifeGained {
            player: PlayerId(2),
            amount: GameInt::new(3),
        },
    );
    let encoded = observations::encode_record(&record);
    assert_eq!(
        observations::decode_record(encoded.clone()).unwrap(),
        record
    );
    let mut retired = encoded.clone();
    let Some(wire::history_record::Kind::Observed(observation)) = &mut retired.kind else {
        panic!("observation")
    };
    observation.kind = Some(wire::history_observation::Kind::LifeGainedPlayer(2));
    assert!(observations::decode_record(retired).is_err());
    let mut invalid = encoded;
    let Some(wire::history_record::Kind::Observed(observation)) = &mut invalid.kind else {
        panic!("observation")
    };
    observation.kind = Some(wire::history_observation::Kind::LifeGained(
        wire::HistoryLifeGain {
            player: 2,
            amount: 0,
        },
    ));
    assert!(observations::decode_record(invalid).is_err());

    let fact = HistoryFact {
        flow: HistoryFlowHandle(1),
        turn: HistoryTurnHandle(1),
        span: HistorySpan::Turn,
        kind: HistoryFactKind::LifeGained {
            player: PlayerId(2),
            amount: GameInt::new(3),
        },
    };
    let encoded = facts::encode(&fact);
    assert_eq!(facts::decode(encoded.clone()).unwrap(), fact);
    let mut retired = encoded.clone();
    retired.kind = Some(wire::history_fact::Kind::LifeGainedPlayer(2));
    assert!(facts::decode(retired).is_err());
    let mut invalid = encoded;
    invalid.kind = Some(wire::history_fact::Kind::LifeGained(
        wire::HistoryLifeGain {
            player: 2,
            amount: -1,
        },
    ));
    assert!(facts::decode(invalid).is_err());
    assert_eq!(RECIPIENT_HISTORY_CODEC_VERSION, 7);
}

fn batch(records: Vec<HistoryRecord>) -> HistoryBatch {
    HistoryBatch {
        projection_epoch: 7,
        records,
    }
}

fn header(fold: &RulesHistoryFold, batch: &HistoryBatch) -> ObservationHeader {
    let cursor = fold.cursor().record();
    ObservationHeader::for_payload(cursor.scope, cursor.head, batch).expect("header")
}

fn bytes(fold: &RulesHistoryFold, batch: &HistoryBatch) -> Vec<u8> {
    encode_recipient_history_batch(fold, header(fold, batch), batch).expect("encode batch")
}

fn primitive_trace() -> HistoryBatch {
    use HistoryObservationKind as Kind;
    use HistoryReference::{Present, Snapshot};
    let damage = Kind::Damage {
        source: Some(Present(10)),
        source_types: 4,
        recipient_types: 0,
        recipient: HistoryRecipient::Player(PlayerId(2)),
        amount: GameInt::new(3),
    };
    batch(vec![
        observed(1, damage.clone()),
        observed(1, damage),
        observed(
            1,
            Kind::Damage {
                source: None,
                source_types: 0,
                recipient_types: vizier_content_magic::PermanentType::Creature.runtime_bit(),
                recipient: HistoryRecipient::Object(Present(30)),
                amount: GameInt::new(1),
            },
        ),
        observed(
            1,
            Kind::CardsDrawn {
                player: PlayerId(1),
                cards: vec![Some(Present(20)), None],
            },
        ),
        observed(
            1,
            Kind::AbilityCostTapped {
                permanent: Some(Present(20)),
                source: Present(10),
            },
        ),
        observed(
            1,
            Kind::AbilityCostTapped {
                permanent: None,
                source: Present(30),
            },
        ),
        observed(
            1,
            Kind::Departed {
                old: Present(20),
                snapshot: Snapshot(HistorySnapshotHandle(120)),
            },
        ),
        observed(
            1,
            Kind::CreatureDied {
                snapshot: Snapshot(HistorySnapshotHandle(120)),
                arrivals: vec![Present(21)],
            },
        ),
        observed(
            1,
            Kind::Departed {
                old: Present(10),
                snapshot: Snapshot(HistorySnapshotHandle(110)),
            },
        ),
    ])
}

fn assert_atomic_rejection(bytes: &[u8], fold: &mut RulesHistoryFold) -> Error {
    let before = fold.clone();
    let error = apply_recipient_history_batch(bytes, fold).expect_err("reject");
    assert_eq!(
        *fold, before,
        "failed delivery must not change head, coverage or facts"
    );
    error
}

#[test]
fn primitive_wire_reconstructs_both_recipient_folds_without_summary_input() {
    void::void_evidence_roundtrips_and_expires_for_both_recipients();
    void::void_native_and_visible_fact_codecs_keep_unit_evidence_and_refuse_false();
    let pack = crate::wire::recipient_test_games::pack();
    for seat in [1, 2] {
        let mut native = fold(&pack, seat);
        let baseline_bytes = encode_recipient_history_checkpoint(&native).expect("bootstrap");
        let mut decoded =
            decode_recipient_history_checkpoint(&baseline_bytes, &pack).expect("baseline");
        assert!(
            decoded
                .complete_summary_at(decoded.position(), HistoryFlowHandle(1))
                .expect("complete")
                .facts
                .is_empty()
        );
        let trace = primitive_trace();
        let delta = bytes(&native, &trace);
        native
            .apply_batch(header(&native, &trace), &trace)
            .expect("native");
        assert!(apply_recipient_history_batch(&delta, &mut decoded).expect("wire"));
        assert_eq!(decoded, native);
        let checkpoint = encode_recipient_history_checkpoint(&decoded).expect("checkpoint");
        assert_eq!(
            decode_recipient_history_checkpoint(&checkpoint, &pack).expect("reconnect"),
            native
        );
        assert!(!apply_recipient_history_batch(&delta, &mut decoded).expect("duplicate"));
        assert_eq!(decoded, native);
        let turn = batch(vec![observed(
            9,
            HistoryObservationKind::TurnBegan {
                ending: HistoryTurnHandle(1),
                player: PlayerId(1),
            },
        )]);
        let delta = bytes(&native, &turn);
        native
            .apply_batch(header(&native, &turn), &turn)
            .expect("native turn");
        apply_recipient_history_batch(&delta, &mut decoded).expect("wire turn");
        assert_eq!(decoded, native);
        let checkpoint = encode_recipient_history_checkpoint(&decoded).expect("turn checkpoint");
        assert_eq!(
            decode_recipient_history_checkpoint(&checkpoint, &pack).expect("turn restore"),
            native
        );
        let facts = decoded
            .complete_summary_at(decoded.position(), HistoryFlowHandle(1))
            .expect("complete");
        assert!(
            facts
                .facts
                .iter()
                .any(|fact| matches!(fact.kind, HistoryFactKind::TurnEnded { .. }))
        );
        assert!(
            !facts
                .facts
                .iter()
                .any(|fact| fact.kind.family().span() == vizier_magic::state::HistorySpan::Turn)
        );
    }
}

#[test]
fn redacted_draw_slots_survive_wire_and_derive_ordinals() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut fold = fold(&pack, 2);
    let draws = batch(vec![observed(
        1,
        HistoryObservationKind::CardsDrawn {
            player: PlayerId(1),
            cards: vec![None, None, None],
        },
    )]);
    let encoded = bytes(&fold, &draws);
    let message = wire::HistoryBatchDelivery::decode(encoded.as_slice()).expect("message");
    let wire::history_record::Kind::Observed(observation) =
        message.records[0].kind.as_ref().expect("kind")
    else {
        panic!("observation")
    };
    let wire::history_observation::Kind::Drawn(draws) = observation.kind.as_ref().expect("kind")
    else {
        panic!("draws")
    };
    assert_eq!(draws.cards.len(), 3);
    assert!(draws.cards.iter().all(|slot| slot.card.is_none()));
    apply_recipient_history_batch(&encoded, &mut fold).expect("draws");
    let ordinals = fold
        .facts_at(
            fold.position(),
            HistoryFlowHandle(1),
            RulesHistoryFamily::Drew,
        )
        .expect("covered")
        .map(|fact| {
            let HistoryFactKind::Drew { card, ordinal, .. } = fact.kind else {
                panic!("draw")
            };
            assert!(card.is_none());
            ordinal
        })
        .collect::<Vec<_>>();
    assert_eq!(ordinals, [1, 2, 3]);
}

#[test]
fn checkpoint_preserves_unknown_and_unsupported_coverage() {
    let pack = crate::wire::recipient_test_games::pack();
    for start in [
        HistoryStart::Game,
        HistoryStart::Turn,
        HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        HistoryStart::Unknown(HistoryUnknown::MissingSegment),
    ] {
        for capabilities in [HistoryCapabilities::ALL, HistoryCapabilities::NONE] {
            let original = fold_from(&pack, 1, start, capabilities);
            let encoded = encode_recipient_history_checkpoint(&original).expect("encode");
            let restored = decode_recipient_history_checkpoint(&encoded, &pack).expect("restore");
            assert_eq!(restored, original);
        }
    }
}

#[test]
fn new_turn_repairs_turn_coverage_without_fabricating_game_history() {
    let pack = crate::wire::recipient_test_games::pack();
    let original = fold_from(
        &pack,
        1,
        HistoryStart::Unknown(HistoryUnknown::MissingSegment),
        HistoryCapabilities::ALL,
    );
    let mut restored = decode_recipient_history_checkpoint(
        &encode_recipient_history_checkpoint(&original).expect("encode"),
        &pack,
    )
    .expect("restore");
    let turn = batch(vec![observed(
        9,
        HistoryObservationKind::TurnBegan {
            ending: HistoryTurnHandle(1),
            player: PlayerId(1),
        },
    )]);
    apply_recipient_history_batch(&bytes(&restored, &turn), &mut restored).expect("turn");
    for family in RulesHistoryFamily::ALL {
        let facts = restored.facts_at(restored.position(), HistoryFlowHandle(1), family);
        if family.span() == vizier_magic::state::HistorySpan::Turn {
            assert_eq!(facts.expect("new turn has known zero").count(), 0);
        } else {
            assert!(
                facts.is_none(),
                "new turn cannot recover missing game evidence"
            );
        }
    }
    assert!(
        restored
            .complete_summary_at(restored.position(), HistoryFlowHandle(1))
            .is_none()
    );
    let roundtrip = decode_recipient_history_checkpoint(
        &encode_recipient_history_checkpoint(&restored).expect("encode"),
        &pack,
    )
    .expect("restore");
    assert_eq!(roundtrip, restored);
}

#[test]
fn checkpoint_flow_player_and_fact_bounds_precede_native_restore() {
    let pack = crate::wire::recipient_test_games::pack();
    let original = encode_recipient_history_checkpoint(&fold(&pack, 1)).expect("encode");
    let message = wire::HistoryCheckpoint::decode(original.as_slice()).expect("message");
    let mut invalid = Vec::new();
    let mut flows = message.clone();
    flows.flows = vec![message.flows[0].clone(); MAX_HISTORY_FLOWS + 1];
    invalid.push(flows);
    let mut players = message.clone();
    players.players = vec![1; MAX_HISTORY_PLAYERS + 1];
    invalid.push(players);
    let mut facts = message.clone();
    facts.flows[0].facts = vec![wire::HistoryFact::default(); MAX_HISTORY_FACTS + 1];
    invalid.push(facts);
    let mut participants = message;
    participants.flows[0]
        .baseline
        .as_mut()
        .expect("baseline")
        .players = vec![1; MAX_HISTORY_PLAYERS + 1];
    invalid.push(participants);
    for invalid in invalid {
        assert_eq!(
            decode_recipient_history_checkpoint(&invalid.encode_to_vec(), &pack),
            Err(Error::TooLarge)
        );
    }
}

#[test]
fn record_order_and_new_flow_baseline_are_preserved() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut original = fold(&pack, 1);
    let mut opening = baseline(HistoryStart::Game, HistoryCapabilities::ALL);
    opening.flow = HistoryFlowHandle(7);
    // Ordered participant input is part of the native payload digest.
    opening.players.reverse();
    let trace = batch(vec![
        HistoryRecord::FlowOpened(opening),
        HistoryRecord::Observed(HistoryObservation {
            flow: HistoryFlowHandle(7),
            turn: HistoryTurnHandle(1),
            kind: HistoryObservationKind::CardsDrawn {
                player: PlayerId(2),
                cards: vec![None],
            },
        }),
    ]);
    let encoded = bytes(&original, &trace);
    let mut decoded = original.clone();
    original
        .apply_batch(header(&original, &trace), &trace)
        .expect("native");
    apply_recipient_history_batch(&encoded, &mut decoded).expect("wire");
    assert_eq!(decoded, original);
}

#[test]
fn delta_scope_epoch_gap_digest_and_duplicate_conflicts_are_atomic() {
    let pack = crate::wire::recipient_test_games::pack();
    let initial = fold(&pack, 1);
    let encoded = bytes(&initial, &primitive_trace());
    let message = wire::HistoryBatchDelivery::decode(encoded.as_slice()).expect("message");
    let mut invalid = Vec::new();
    let mut foreign = message.clone();
    foreign.scope.as_mut().expect("scope").recipient = 2;
    invalid.push(foreign);
    let mut epoch = message.clone();
    epoch.projection_epoch = 8;
    invalid.push(epoch);
    let mut gap = message.clone();
    gap.previous.as_mut().expect("previous").sequence = 2;
    gap.next.as_mut().expect("next").sequence = 3;
    invalid.push(gap);
    let mut digest = message.clone();
    digest.next.as_mut().expect("next").digest[0] ^= 1;
    invalid.push(digest);
    let mut previous = message.clone();
    previous.previous.as_mut().expect("previous").digest[0] ^= 1;
    invalid.push(previous);
    for message in invalid {
        assert_atomic_rejection(&message.encode_to_vec(), &mut initial.clone());
    }
    let mut accepted = initial.clone();
    apply_recipient_history_batch(&encoded, &mut accepted).expect("apply");
    let mut conflict = message;
    conflict.next.as_mut().expect("next").digest[0] ^= 1;
    assert_atomic_rejection(&conflict.encode_to_vec(), &mut accepted);
    let second = bytes(&accepted, &batch(vec![]));
    apply_recipient_history_batch(&second, &mut accepted).expect("second");
    assert_atomic_rejection(&encoded, &mut accepted);
}

#[test]
fn invalid_late_primitive_cannot_partially_apply_earlier_records() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut base = fold(&pack, 1);
    let mut trace = primitive_trace();
    trace.records.push(observed(
        1,
        HistoryObservationKind::Damage {
            source: None,
            source_types: 0,
            recipient_types: 0,
            recipient: HistoryRecipient::Player(PlayerId(2)),
            amount: GameInt::ZERO,
        },
    ));
    assert!(encode_recipient_history_batch(&base, header(&base, &trace), &trace).is_err());
    // Encode malformed input directly, with a valid native canonical digest,
    // to exercise decoding's semantic gate independently of encoding's gate.
    let header = header(&base, &trace);
    let message = wire::HistoryBatchDelivery {
        schema_version: RECIPIENT_HISTORY_CODEC_VERSION,
        scope: Some(encode_scope(&header.scope)),
        previous: Some(encode_position(header.previous)),
        next: Some(encode_position(header.next)),
        projection_epoch: 7,
        records: trace
            .records
            .iter()
            .map(observations::encode_record)
            .collect(),
    };
    assert!(matches!(
        assert_atomic_rejection(&message.encode_to_vec(), &mut base),
        Error::History(_)
    ));
}

#[test]
fn unknown_fields_duplicate_tags_and_nonminimal_bytes_reject() {
    let pack = crate::wire::recipient_test_games::pack();
    let base = fold(&pack, 1);
    let original = bytes(&base, &primitive_trace());
    for suffix in [vec![0x78, 1], vec![0x08, 1], vec![0x08, 0x81, 0]] {
        let mut noncanonical = original.clone();
        noncanonical.extend(suffix);
        assert_eq!(
            assert_atomic_rejection(&noncanonical, &mut base.clone()),
            Error::Noncanonical
        );
    }
    let mut checkpoint = encode_recipient_history_checkpoint(&base).expect("encode");
    checkpoint.extend([0x78, 1]);
    assert_eq!(
        decode_recipient_history_checkpoint(&checkpoint, &pack),
        Err(Error::Noncanonical)
    );
}

#[test]
fn byte_record_and_nested_occurrence_bounds_reject_before_folding() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut base = fold(&pack, 1);
    let message = wire::HistoryBatchDelivery::decode(bytes(&base, &primitive_trace()).as_slice())
        .expect("message");
    let oversized = vec![0; MAXIMUM_RECIPIENT_HISTORY_BYTES + 1];
    assert_eq!(
        assert_atomic_rejection(&oversized, &mut base),
        Error::TooLarge
    );
    assert_eq!(
        decode_recipient_history_checkpoint(&oversized, &pack),
        Err(Error::TooLarge)
    );
    let mut records = message.clone();
    records.records = vec![
        wire::HistoryRecord::default();
        vizier_magic::recipient::history::MAX_HISTORY_RECORDS + 1
    ];
    assert_eq!(
        assert_atomic_rejection(&records.encode_to_vec(), &mut base),
        Error::TooLarge
    );
    let mut nested = message;
    nested.records = vec![wire::HistoryRecord {
        kind: Some(wire::history_record::Kind::Observed(
            wire::HistoryObservation {
                flow: 1,
                turn: 1,
                kind: Some(wire::history_observation::Kind::Drawn(wire::HistoryDraws {
                    player: 1,
                    cards: vec![
                        wire::HistoryDrawCard::default();
                        vizier_magic::recipient::history::MAX_HISTORY_RECORDS + 1
                    ],
                })),
            },
        )),
    }];
    assert_eq!(
        assert_atomic_rejection(&nested.encode_to_vec(), &mut base),
        Error::TooLarge
    );
}

#[test]
fn checkpoint_domain_pack_and_canonical_flow_order_are_checked() {
    let pack = crate::wire::recipient_test_games::pack();
    let base = fold(&pack, 1);
    let encoded = encode_recipient_history_checkpoint(&base).expect("encode");
    let message = wire::HistoryCheckpoint::decode(encoded.as_slice()).expect("message");
    let mut invalid = Vec::new();
    let mut foreign = message.clone();
    foreign
        .cursor
        .as_mut()
        .expect("cursor")
        .scope
        .as_mut()
        .expect("scope")
        .content[0] ^= 1;
    invalid.push(foreign);
    let mut family = message.clone();
    family.flows[0].coverage[0].family = 8;
    invalid.push(family);
    let mut coverage = message.clone();
    coverage.flows[0].coverage[0].coverage = 99;
    invalid.push(coverage);
    let mut capabilities = message.clone();
    capabilities.flows[0]
        .baseline
        .as_mut()
        .expect("baseline")
        .capabilities = 128;
    invalid.push(capabilities);
    let mut turn = message.clone();
    turn.flows[0].baseline.as_mut().expect("baseline").turn = 0;
    invalid.push(turn);
    let mut participant = message.clone();
    participant.players = vec![1, 1];
    invalid.push(participant);
    let mut missing = message.clone();
    missing.cursor = None;
    invalid.push(missing);
    let mut version = message.clone();
    version.schema_version = 2;
    invalid.push(version);
    for (index, invalid) in invalid.into_iter().enumerate() {
        assert!(
            decode_recipient_history_checkpoint(&invalid.encode_to_vec(), &pack).is_err(),
            "invalid checkpoint case {index}"
        );
    }
    let mut unordered = message;
    let mut second = unordered.flows[0].clone();
    second.baseline.as_mut().expect("baseline").flow = 7;
    unordered.flows.insert(0, second);
    assert_eq!(
        decode_recipient_history_checkpoint(&unordered.encode_to_vec(), &pack),
        Err(Error::Noncanonical)
    );
}

#[test]
fn checkpoint_fact_domains_and_unknown_family_contents_reject() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut base = fold(&pack, 1);
    apply_recipient_history_batch(&bytes(&base, &primitive_trace()), &mut base).expect("trace");
    let encoded = encode_recipient_history_checkpoint(&base).expect("encode");
    let message = wire::HistoryCheckpoint::decode(encoded.as_slice()).expect("message");
    let mut invalid = Vec::new();
    let mut unknown = message.clone();
    unknown.flows[0].coverage[0].coverage = wire::HistoryCoverage::MissingSegment as i32;
    invalid.push(unknown);
    let mut lifetime = message.clone();
    lifetime.flows[0].facts[0].span = wire::HistorySpan::Game as i32;
    invalid.push(lifetime);
    let mut zero = message.clone();
    let Some(wire::history_fact::Kind::Damage(damage)) = zero.flows[0].facts[0].kind.as_mut()
    else {
        panic!("damage")
    };
    damage.source = Some(wire::HistoryReference {
        kind: Some(wire::history_reference::Kind::Present(0)),
    });
    invalid.push(zero);
    let mut bad_types = message.clone();
    let Some(wire::history_fact::Kind::Damage(damage)) = bad_types.flows[0].facts[0].kind.as_mut()
    else {
        panic!("damage")
    };
    damage.source_types = 256;
    invalid.push(bad_types);
    let mut player_with_types = message.clone();
    let Some(wire::history_fact::Kind::Damage(damage)) =
        player_with_types.flows[0].facts[0].kind.as_mut()
    else {
        panic!("damage")
    };
    damage.recipient_types = u32::from(vizier_content_magic::PermanentType::Creature.runtime_bit());
    invalid.push(player_with_types);
    let mut duplicate = message.clone();
    let repeated = duplicate.flows[0]
        .facts
        .iter()
        .find(|fact| matches!(fact.kind, Some(wire::history_fact::Kind::Drew(_))))
        .expect("draw fact")
        .clone();
    duplicate.flows[0].facts.push(repeated);
    invalid.push(duplicate);
    let mut ordinal = message;
    let drew = ordinal.flows[0]
        .facts
        .iter_mut()
        .find_map(|fact| match &mut fact.kind {
            Some(wire::history_fact::Kind::Drew(draw)) => Some(draw),
            _ => None,
        })
        .expect("draw");
    drew.ordinal = 77;
    invalid.push(ordinal);
    for (index, invalid) in invalid.into_iter().enumerate() {
        assert!(
            decode_recipient_history_checkpoint(&invalid.encode_to_vec(), &pack).is_err(),
            "invalid fact case {index}"
        );
    }
}

#[test]
fn wire_reconcile_detects_summary_mismatch_without_replacing_evidence() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut base = fold(&pack, 1);
    apply_recipient_history_batch(&bytes(&base, &primitive_trace()), &mut base).expect("trace");
    let restored = decode_recipient_history_checkpoint(
        &encode_recipient_history_checkpoint(&base).expect("encode"),
        &pack,
    )
    .expect("restore");
    let summary = base
        .complete_summary_at(base.position(), HistoryFlowHandle(1))
        .expect("summary");
    let summary_facts: Vec<_> = summary.facts.iter().cloned().collect();
    restored
        .reconcile(restored.position(), HistoryFlowHandle(1), &summary_facts)
        .expect("reconcile");
    let mut wrong_facts = summary_facts;
    wrong_facts.remove(0);
    assert!(matches!(
        restored.reconcile(restored.position(), HistoryFlowHandle(1), &wrong_facts),
        Err(HistoryError::SummaryMismatch(_))
    ));
    assert_eq!(restored, base);
}

#[test]
fn permanent_acquisition_preserves_exact_snapshot() {
    let pack = crate::wire::recipient_test_games::pack();
    let mut history = fold(&pack, 1);
    let acquired = |permanent, controller| HistoryObservationKind::PermanentAcquired {
        permanent,
        controller: PlayerId(controller),
    };
    let old = HistoryReference::Present(10);
    let snapshot = HistoryReference::Snapshot(HistorySnapshotHandle(20));
    for primitive in [acquired(old, 3), acquired(snapshot, 1)] {
        let invalid = batch(vec![observed(1, primitive)]);
        assert!(
            encode_recipient_history_batch(&history, header(&history, &invalid), &invalid).is_err()
        );
    }
    let at_turn = batch(vec![
        observed(1, acquired(old, 1)),
        observed(1, acquired(old, 1)),
        observed(1, HistoryObservationKind::Departed { old, snapshot }),
        observed(1, acquired(HistoryReference::Present(11), 2)),
    ]);
    apply_recipient_history_batch(&bytes(&history, &at_turn), &mut history).unwrap();
    let checkpoint = encode_recipient_history_checkpoint(&history).unwrap();
    let mut restored = decode_recipient_history_checkpoint(&checkpoint, &pack).unwrap();
    let summary = restored
        .complete_summary_at(restored.position(), HistoryFlowHandle(1))
        .unwrap();
    let facts = &summary.facts;
    assert_eq!(facts.len(), 2);
    assert!(facts.iter().any(|fact| matches!(fact.kind, HistoryFactKind::PermanentAcquired { permanent, controller: PlayerId(1) } if permanent == snapshot)));
    assert!(!facts.iter().any(|fact| matches!(
        fact.kind,
        HistoryFactKind::PermanentAcquired {
            permanent: HistoryReference::Present(11),
            controller: PlayerId(1)
        }
    )));

    let mut forged: Vec<_> = facts.iter().cloned().collect();
    let receipt = forged
        .iter_mut()
        .find(|fact| {
            matches!(fact.kind, HistoryFactKind::PermanentAcquired { permanent, .. }
            if permanent == snapshot)
        })
        .unwrap();
    let HistoryFactKind::PermanentAcquired { controller, .. } = &mut receipt.kind else {
        unreachable!();
    };
    *controller = PlayerId(2);
    assert_eq!(
        restored.reconcile(restored.position(), HistoryFlowHandle(1), &forged),
        Err(HistoryError::SummaryMismatch(
            RulesHistoryFamily::PermanentAcquired
        )),
    );

    let next_turn = batch(vec![observed(
        2,
        HistoryObservationKind::TurnBegan {
            ending: HistoryTurnHandle(1),
            player: PlayerId(1),
        },
    )]);
    apply_recipient_history_batch(&bytes(&restored, &next_turn), &mut restored).unwrap();
    let summary = restored
        .complete_summary_at(restored.position(), HistoryFlowHandle(1))
        .unwrap();
    assert!(
        !summary
            .facts
            .iter()
            .any(|fact| matches!(fact.kind, HistoryFactKind::PermanentAcquired { .. }))
    );
    let expired = batch(vec![observed(
        1,
        acquired(HistoryReference::Present(11), 2),
    )]);
    let encoded = header(&restored, &expired);
    assert!(encode_recipient_history_batch(&restored, encoded, &expired).is_err());
}
