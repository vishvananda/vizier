use vizier_core::{DeterministicRng, MatchId, PlayerId};

use crate::{CardPack, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

use super::*;
#[path = "mutate_tests.rs"]
mod mutate_tests;

#[test]
fn subgame_lifecycle_events_round_trip() {
    use crate::state::{
        CauseRef, ContinuationId, EndReason, EventProvenance, FlowId, GameInstanceId,
        GameInstanceState, GameInstanceStatus, PlayerOutcome, RuleTag, RulesSource,
        SuspendedParent, TopologyDescriptor, TransactionId, VisibilityScope, WinLossDraw,
    };
    crate::wire::day_night::tests::assertions();
    crate::wire::dungeon::tests::assert_roundtrip();
    let match_id = MatchId([29; 16]);
    let game = GameInstanceId::from_index(1);
    let (mut child, _) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
    )
    .expect("fresh child");
    child.parent = Some(SuspendedParent {
        game: GameInstanceId::from_index(0),
        flow: FlowId::from_parts(0, 1),
        continuation: ContinuationId(3),
    });
    let complete = GameInstanceStatus::Complete {
        event: EventSeq(7),
        outcomes: vec![
            PlayerOutcome {
                player: PlayerId(1),
                result: WinLossDraw::Draw,
            },
            PlayerOutcome {
                player: PlayerId(2),
                result: WinLossDraw::Draw,
            },
        ],
        reason: EndReason::Rule(RuleTag(729)),
    };
    let kinds = [
        MagicEventKind::GameInstanceCreated(Box::new(child)),
        MagicEventKind::GameInstanceStatusChanged {
            game,
            before: GameInstanceStatus::Running,
            after: complete.clone(),
        },
        MagicEventKind::GameInstanceStatusChanged {
            game,
            before: complete,
            after: GameInstanceStatus::Retired { event: EventSeq(7) },
        },
    ];
    for kind in kinds {
        let event = CommittedEvent {
            sequence: EventSeq(7),
            provenance: EventProvenance {
                source: RulesSource::Rule(RuleTag(729)),
                cause: CauseRef::Rule(RuleTag(729)),
                parent: None,
                transaction: TransactionId(3),
            },
            visibility: VisibilityScope::Private,
            kind,
        };
        assert_eq!(
            decode_event(encode_event(&event), match_id).expect("subgame event"),
            event
        );
    }
}

#[test]
fn private_setup_shuffles_round_trip_and_replay_exact_rng_transcripts() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("mountain");
    let bolt = pack
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .expect("bolt");
    let deck = (0..10)
        .map(|index| if index % 2 == 0 { mountain } else { bolt })
        .collect::<Vec<_>>();
    let engine = MagicEngine::new_shuffled_complete_match(
        MatchId(*b"wire-shuffle-001"),
        [8; 32],
        pack.clone(),
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .expect("shuffled match");
    let record = engine.serialization_record();
    let bytes = encode_replay_bytes(&record.initial_state, &record.batches);

    let (initial, batches) = decode_replay_bytes(&bytes, &pack).expect("shuffle replay");
    assert_eq!(initial, record.initial_state);
    assert_eq!(batches, record.batches);
    assert_eq!(
        MagicEngine::production_replay(initial, &batches).expect("production replay"),
        record.state
    );
}

#[test]
fn committed_semantic_batches_round_trip_and_replay() {
    super::exploit_tests::room_full_unlock_retains_actor_and_incarnation();
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut engine = MagicEngine::new(
        MatchId([7; 16]),
        [1; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let initial = engine.state().clone();
    let meta = MagicCommandMeta {
        match_id: MatchId([7; 16]),
        command_id: vizier_core::ClientCommandId(1),
        actor: vizier_core::ActorId(101),
        player: PlayerId(1),
        base_revision: StateRevision(0),
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        engine.submit(
            MagicCommandMeta {
                match_id: MatchId([7; 16]),
                command_id: ClientCommandId(2),
                actor: ActorId(102),
                player: PlayerId(2),
                base_revision: StateRevision(1),
                origin: CommandOrigin::PriorityPolicy {
                    profile_revision: 4,
                    yield_id: Some(9),
                },
            },
            MagicCommand::PassPriority,
        ),
        MagicOutcome::Committed(_)
    ));
    let (decoded_initial, batches) =
        decode_replay_bytes(&encode_replay_bytes(&initial, engine.batches()), &pack)
            .expect("wire replay");
    assert_eq!(decoded_initial, initial);
    assert_eq!(batches, engine.batches());
    let restored =
        MagicEngine::production_replay(decoded_initial, &batches).expect("semantic replay");
    assert_eq!(restored, *engine.state());
}

#[test]
fn typed_damage_event_round_trips_source_and_recipients() {
    let match_id = MatchId([8; 16]);
    let source = vizier_core::ObjectId::from_parts(3, 1);
    let target = vizier_core::ObjectId::from_parts(4, 1);
    let event = CommittedEvent {
        sequence: EventSeq(7),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Object(crate::state::ObjectReference::Live(source)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(119)),
            parent: Some(EventSeq(6)),
            transaction: crate::state::TransactionId(5),
        },
        visibility: crate::state::VisibilityScope::Players(vec![PlayerId(1), PlayerId(2)]),
        kind: MagicEventKind::DamageDealt(DamageEvent {
            results: vec![crate::state::DamageLifeLoss {
                game: game_id(0),
                player: PlayerId(2),
                amount: 0_i64.into(),
            }],
            assignments: vec![DamageSourceAssignment {
                source: crate::state::ObjectReference::Live(source),
                combat: true,
                deathtouch: true,
                infect: None,
                recipients: vec![
                    DamageRecipient::Player {
                        game: game_id(0),
                        player: PlayerId(2),
                        amount: 3_i64.into(),
                    },
                    DamageRecipient::Object {
                        object: target,
                        amount: 1_i64.into(),
                    },
                ],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: vec![
                crate::state::DamagePrevention::Shield(crate::state::DamagePreventionResult {
                    effect: crate::state::EffectId::from_parts(5, 1),
                    prevented: 2_i64.into(),
                    shield_before: 3_i64.into(),
                    shield_after: 1_i64.into(),
                }),
                crate::state::DamagePrevention::Receipt(Box::new(
                    crate::state::PreventedDamageReceipt {
                        source: crate::state::ObjectReference::Live(source),
                        recipient: DamageRecipient::Object {
                            object: target,
                            amount: 2_i64.into(),
                        },
                        by: Some(crate::state::ObjectReference::Live(target)),
                    },
                )),
            ],
        }),
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("damage event"),
        event
    );
}

#[test]
fn copy_state_and_stack_target_events_round_trip() {
    mutate_tests::mutation_components_and_event_round_trip();
    let match_id = MatchId([18; 16]);
    let object = vizier_core::ObjectId::from_parts(3, 1);
    let target = vizier_core::ObjectId::from_parts(4, 1);
    let provenance = crate::state::EventProvenance {
        source: crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        cause: crate::state::CauseRef::Rule(crate::state::RuleTag(707)),
        parent: Some(EventSeq(11)),
        transaction: crate::state::TransactionId(9),
    };
    let copy = crate::state::CopyState {
        copiable: crate::state::CopiableValues {
            mana_cost: Some(vizier_content_magic::CostExprId::from_index(17)),
            name: vizier_content_magic::CardNameId::from_index(7),
            colors: vizier_content_magic::ColorSet::from_bits(0b00010).expect("blue"),
            type_line: vizier_content_magic::TypeLine {
                supertypes: vizier_content_magic::TypeList::default(),
                card_types: [vizier_content_magic::CardTypeId::from_index(2)].into(),
                subtypes: [vizier_content_magic::SubtypeId::from_index(3)].into(),
            },
            abilities: [vizier_content_magic::AbilityDefId::from_index(5)].into(),
            keywords: vizier_content_magic::TypeList::default(),
            power: Some(4_i64.into()),
            toughness: Some(5_i64.into()),
            loyalty: None,
            defense: None,
        },
        copied_from: crate::state::ObjectReference::Live(target),
        creator: None,
        established_at: crate::state::Timestamp(12),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    };
    let copy_event = CommittedEvent {
        sequence: EventSeq(12),
        provenance: provenance.clone(),
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::CopyStateChanged {
            object,
            before: None,
            after: Some(Box::new(copy)),
        },
    };
    assert_eq!(
        decode_event(encode_event(&copy_event), match_id).expect("copy-state event"),
        copy_event
    );

    let choices_event = CommittedEvent {
        sequence: EventSeq(13),
        provenance,
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::StackChoicesChanged {
            object,
            before: Box::new(crate::state::StackChoices::default()),
            after: Box::new(crate::state::StackChoices {
                sneak: None,
                target_groups: vec![crate::state::TargetGroup {
                    occurrence: crate::state::TargetOccurrenceId(1),
                    restriction: crate::state::TargetSpecId(0),
                    targets: vec![crate::state::TargetRef::Object(target)],
                }],
                ..crate::state::StackChoices::default()
            }),
        },
    };
    assert_eq!(
        decode_event(encode_event(&choices_event), match_id).expect("stack-choices event"),
        choices_event
    );
}

#[test]
fn private_random_selection_event_round_trips_exact_rng_transcript() {
    let match_id = MatchId([12; 16]);
    let candidates = vec![
        vizier_core::ObjectId::from_parts(3, 1),
        vizier_core::ObjectId::from_parts(4, 1),
        vizier_core::ObjectId::from_parts(5, 1),
    ];
    let mut remaining = candidates.clone();
    let rng_before = DeterministicRng::new(match_id, [13; 32], 0).snapshot();
    let mut rng = DeterministicRng::from_snapshot(rng_before);
    let first = rng.uniform_index(3).expect("first draw");
    let first_selected = remaining.swap_remove(usize::try_from(first.result).expect("first index"));
    let second = rng.uniform_index(2).expect("second draw");
    let second_selected =
        remaining.swap_remove(usize::try_from(second.result).expect("second index"));
    let event = CommittedEvent {
        sequence: EventSeq(10),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(701)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(701)),
            parent: Some(EventSeq(9)),
            transaction: crate::state::TransactionId(8),
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::RegionRandomSelection(Box::new(RegionRandomSelectionEvent {
            game: game_id(0),
            region: crate::state::RegionId::from_index(3),
            candidates,
            selected: vec![first_selected, second_selected],
            rng_before,
            rng_after: rng.snapshot(),
            draws: vec![first, second],
        })),
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("random selection event"),
        event
    );
}

#[test]
fn public_random_outcome_event_round_trips_exact_rng_transcript() {
    let match_id = MatchId([15; 16]);
    let rng_before = DeterministicRng::new(match_id, [16; 32], 0).snapshot();
    let mut rng = DeterministicRng::from_snapshot(rng_before);
    let draw = rng.uniform_index(2).expect("binary draw");
    let random = RandomOutcomeEvent {
        game: game_id(0),
        rng_before,
        rng_after: rng.snapshot(),
        draw,
    };
    let event = CommittedEvent {
        sequence: EventSeq(12),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(702)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(702)),
            parent: Some(EventSeq(11)),
            transaction: crate::state::TransactionId(9),
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::RandomOutcome(Box::new(random)),
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("random outcome event"),
        event
    );
    let coin = CommittedEvent {
        kind: MagicEventKind::ObjectCoinFlip(Box::new(crate::state::ObjectCoinFlipEvent {
            random,
            player: PlayerId(2),
            object: vizier_core::ObjectId::from_parts(8, 3),
            ordinal: 2,
        })),
        ..event
    };
    assert_eq!(
        decode_event(encode_event(&coin), match_id).expect("object coin flip event"),
        coin
    );
    let called = CommittedEvent {
        kind: MagicEventKind::CalledCoinFlip(Box::new(crate::state::CalledCoinFlipEvent {
            random,
            player: PlayerId(2),
            call_heads: random.draw.result == 0,
            ordinal: 3,
        })),
        ..coin
    };
    assert_eq!(
        decode_event(encode_event(&called), match_id).expect("called coin flip event"),
        called
    );
}

#[test]
fn private_region_reorder_event_round_trips_identity_change() {
    let match_id = MatchId([14; 16]);
    let before = vec![
        vizier_core::ObjectId::from_parts(3, 1),
        vizier_core::ObjectId::from_parts(4, 1),
        vizier_core::ObjectId::from_parts(5, 1),
    ];
    let event = CommittedEvent {
        sequence: EventSeq(11),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(701)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(701)),
            parent: Some(EventSeq(10)),
            transaction: crate::state::TransactionId(9),
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::RegionReordered(RegionReorderEvent {
            game: game_id(0),
            region: crate::state::RegionId::from_index(3),
            before: before.clone(),
            after: before.iter().rev().copied().collect(),
            affected: before,
            before_identity_epoch: 4,
            after_identity_epoch: 5,
        }),
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("region reorder event"),
        event
    );
}

#[test]
fn private_library_shuffle_round_trips_its_excluded_objects() {
    let match_id = MatchId([16; 16]);
    let before = vec![
        vizier_core::ObjectId::from_parts(3, 1),
        vizier_core::ObjectId::from_parts(4, 1),
        vizier_core::ObjectId::from_parts(5, 1),
    ];
    let mut rng = DeterministicRng::new(match_id, [13; 32], 0);
    let rng_before = rng.snapshot();
    let draw = rng.uniform_index(2).unwrap();
    let mut after = before.clone();
    after.swap(2, 2 * usize::try_from(draw.result).unwrap());
    let event = CommittedEvent {
        sequence: EventSeq(11),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(701)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(701)),
            parent: Some(EventSeq(10)),
            transaction: crate::state::TransactionId(9),
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::RegionShuffled(Box::new(RegionShuffleEvent {
            game: game_id(0),
            region: crate::state::RegionId::from_index(3),
            excluded: vec![before[1]],
            before,
            after,
            before_identity_epoch: 4,
            after_identity_epoch: 5,
            rng_before,
            rng_after: rng.snapshot(),
            draws: vec![draw],
        })),
    };
    assert_eq!(decode_event(encode_event(&event), match_id).unwrap(), event);
}

#[test]
fn typed_team_participation_event_round_trips() {
    let match_id = MatchId([9; 16]);
    let event = CommittedEvent {
        sequence: EventSeq(7),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(704)),
            cause: crate::state::CauseRef::Event(EventSeq(6)),
            parent: Some(EventSeq(6)),
            transaction: crate::state::TransactionId(5),
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::TeamParticipationChanged {
            game: game_id(0),
            team: crate::state::TeamId(2),
            before: crate::state::TeamParticipation::Playing,
            after: crate::state::TeamParticipation::Lost {
                event: EventSeq(7),
                reason: crate::state::EndReason::LifeTotal,
            },
        },
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("team event"),
        event
    );
}

#[test]
fn typed_failed_draw_attempt_event_round_trips() {
    let match_id = MatchId([10; 16]);
    let event = CommittedEvent {
        sequence: EventSeq(8),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(121)),
            cause: crate::state::CauseRef::Event(EventSeq(7)),
            parent: Some(EventSeq(7)),
            transaction: crate::state::TransactionId(6),
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::FailedDrawAttemptsChanged {
            game: game_id(0),
            player: PlayerId(2),
            before: 0,
            after: 2,
        },
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("failed draw event"),
        event
    );
}

#[test]
fn typed_component_owner_event_round_trips() {
    let match_id = MatchId([11; 16]);
    let event = CommittedEvent {
        sequence: EventSeq(9),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(407)),
            cause: crate::state::CauseRef::Event(EventSeq(8)),
            parent: Some(EventSeq(8)),
            transaction: crate::state::TransactionId(7),
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::ComponentOwnerChanged {
            component: crate::state::CardComponentId::from_index(3),
            before: crate::state::ComponentOwner::Player(PlayerId(2)),
            after: crate::state::ComponentOwner::Player(PlayerId(1)),
        },
    };

    assert_eq!(
        decode_event(encode_event(&event), match_id).expect("component owner event"),
        event
    );
}

#[test]
fn discard_zone_reason_round_trips_every_cause() {
    for cause in [
        crate::state::DiscardCause::Effect,
        crate::state::DiscardCause::Cost,
        crate::state::DiscardCause::TurnBased,
        crate::state::DiscardCause::Cycling,
    ] {
        let expected = crate::state::ZoneMoveReason::Discard(cause);
        assert_eq!(
            decode::decode_zone_move_reason(decode::encode_zone_move_reason(expected))
                .expect("discard reason"),
            expected
        );
    }
}

#[test]
fn sacrifice_zone_reason_round_trips() {
    super::exploit_tests::exploit_zone_reason_preserves_source_incarnation();
    let expected = crate::state::ZoneMoveReason::Sacrifice;
    assert_eq!(
        decode::decode_zone_move_reason(decode::encode_zone_move_reason(expected))
            .expect("sacrifice reason"),
        expected
    );
}

#[test]
fn library_placement_evidence_round_trips_and_rejects_unknown_permission() {
    use crate::state::{LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder};
    use wire::library_placement_evidence::{Edge, Order};
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        for order in [
            LibraryPlacementOrder::Public,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
            LibraryPlacementOrder::ChosenBy(PlayerId(2)),
        ] {
            let expected = LibraryPlacementEvidence { edge, order };
            assert_eq!(
                library_placement::decode(library_placement::encode(expected)).unwrap(),
                expected
            );
        }
    }
    for edge in [0, 3, -1] {
        assert!(
            library_placement::decode(wire::LibraryPlacementEvidence {
                edge,
                order: Some(Order::Public(wire::Empty {}))
            })
            .is_err()
        );
    }
    assert!(
        library_placement::decode(wire::LibraryPlacementEvidence {
            edge: Edge::Top as i32,
            order: None
        })
        .is_err()
    );
}

#[test]
fn zone_batch_codec_preserves_optional_library_placement_evidence() {
    use crate::state::{
        CharacteristicRules, EventProvenance, LibraryEdge, LibraryPlacementEvidence,
        LibraryPlacementOrder, ObjectLocation, ObjectRole, RulesSource, VisibilityScope,
        ZoneChangeContext, ZoneChangeRequest,
    };
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let game = MagicEngine::new_with_opening_hands(
        MatchId([33; 16]),
        [9; 32],
        pack.clone(),
        [(PlayerId(1), vec![land; 2]), (PlayerId(2), vec![land; 2])],
        1,
    )
    .unwrap();
    let state = game.state();
    let instance = state.active_instance();
    let zones = &instance.players[&PlayerId(1)].regions;
    let object = instance.regions.get(zones.hand).unwrap().loose_objects[0];
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        let request = ZoneChangeRequest::move_to(
            object,
            instance.id,
            ObjectLocation {
                region: zones.library,
                container: None,
            },
            match edge {
                LibraryEdge::Top => RegionPlacement::Top,
                LibraryEdge::Bottom => RegionPlacement::Bottom,
            },
            ObjectRole::ZoneCard,
        );
        for permission in [
            None,
            Some(LibraryPlacementOrder::Public),
            Some(LibraryPlacementOrder::ChosenBy(PlayerId(1))),
        ] {
            let mut request = request.clone();
            request.library_placement =
                permission.map(|order| LibraryPlacementEvidence { edge, order });
            let batch = crate::state::propose_zone_changes(
                state,
                &ZoneChangeContext {
                    catalog: pack.catalog(),
                    characteristic_rules: &CharacteristicRules::default(),
                },
                &[request],
            )
            .unwrap();
            let bytes = encode_zone_batch(&batch).encode_to_vec();
            let decoded =
                decode_zone_batch(wire::ZoneChangeBatch::decode(bytes.as_slice()).unwrap())
                    .unwrap();
            assert_eq!(decoded, batch);
            let event = CommittedEvent {
                sequence: state.next_event(),
                provenance: EventProvenance {
                    source: RulesSource::Rule(crate::state::RuleTag(729)),
                    cause: crate::state::CauseRef::Rule(crate::state::RuleTag(729)),
                    parent: None,
                    transaction: state.serialization_record().next_transaction,
                },
                visibility: VisibilityScope::Private,
                kind: MagicEventKind::ZoneChanged(decoded),
            };
            let mut applied = state.clone();
            crate::state::apply_committed_event(&mut applied, &event).unwrap();
        }
    }
}

#[test]
fn replay_rejects_inconsistent_batch_envelopes() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut engine = MagicEngine::new(
        MatchId([7; 16]),
        [1; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let initial = engine.state().clone();
    let meta = MagicCommandMeta {
        match_id: MatchId([7; 16]),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: StateRevision(0),
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    let replay =
        wire::ReplayLog::decode(encode_replay_bytes(&initial, engine.batches()).as_slice())
            .expect("replay log");

    let mut wrong_command = replay.clone();
    wrong_command.batches[0].command = Some(core::ClientCommandId { value: 2 });
    assert_invalid_batch(&wrong_command, &pack);
    let mut wrong_actor = replay.clone();
    wrong_actor.batches[0].actor = Some(core::ActorId { value: 0 });
    assert_invalid_batch(&wrong_actor, &pack);
    let mut wrong_first_event = replay.clone();
    wrong_first_event.batches[0].first_event = Some(core::EventSeq { value: 99 });
    assert_invalid_batch(&wrong_first_event, &pack);
    let mut wrong_parent = replay.clone();
    wrong_parent.batches[0].events[0]
        .provenance
        .as_mut()
        .expect("provenance")
        .parent = Some(core::EventSeq { value: 99 });
    assert_invalid_batch(&wrong_parent, &pack);
    let mut wrong_revision = replay;
    wrong_revision.batches[0].revision = Some(core::StateRevision { value: 2 });
    assert_invalid_batch(&wrong_revision, &pack);
}

#[test]
fn replay_rejects_corrupt_history_boundaries() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut engine = MagicEngine::new(
        MatchId([7; 16]),
        [1; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let initial = engine.state().clone();
    for (command, actor, player) in [
        (ClientCommandId(1), ActorId(101), PlayerId(1)),
        (ClientCommandId(2), ActorId(102), PlayerId(2)),
    ] {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: MatchId([7; 16]),
                command_id: command,
                actor,
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    let replay =
        wire::ReplayLog::decode(encode_replay_bytes(&initial, engine.batches()).as_slice())
            .expect("replay log");

    let mut missing = replay.clone();
    missing.batches.remove(0);
    assert_replay_error(
        &missing,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.batches",
    );
    let mut duplicate = replay.clone();
    duplicate.batches.insert(1, duplicate.batches[0].clone());
    assert_replay_error(
        &duplicate,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.batches",
    );
    let mut reordered = replay.clone();
    reordered.batches.swap(0, 1);
    assert_replay_error(
        &reordered,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.batches",
    );
    let mut bad_chain = replay.clone();
    bad_chain.batches[0].event_chain_hash = Some(encode_hash(vizier_core::Hash256([9; 32])));
    assert_replay_error(
        &bad_chain,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.batches",
    );
    let mut bad_state = replay.clone();
    bad_state.batches[0].state_hash = Some(encode_hash(vizier_core::Hash256([9; 32])));
    assert_replay_error(
        &bad_state,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.batches",
    );
    let mut bad_footer = replay.clone();
    bad_footer.footer.as_mut().expect("footer").revision = Some(core::StateRevision { value: 99 });
    assert_replay_error(
        &bad_footer,
        &pack,
        crate::WireErrorKind::ReplayMismatch,
        "replay.footer",
    );
    let mut wrong_header = replay;
    wrong_header.header.as_mut().expect("header").match_id =
        Some(core::MatchId { value: vec![8; 16] });
    assert_replay_error(
        &wrong_header,
        &pack,
        crate::WireErrorKind::HeaderMismatch,
        "replay.initial_state.header",
    );
}

fn assert_invalid_batch(value: &wire::ReplayLog, pack: &CardPack) {
    assert_replay_error(
        value,
        pack,
        crate::WireErrorKind::InvalidBatchEnvelope,
        "batch",
    );
}

fn assert_replay_error(
    value: &wire::ReplayLog,
    pack: &CardPack,
    kind: crate::WireErrorKind,
    field: &'static str,
) {
    let error = decode_replay_bytes(&value.encode_to_vec(), pack).expect_err("invalid replay");
    assert_eq!((error.kind, error.field), (kind, field));
}

#[test]
fn unknown_required_event_kind_is_rejected() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .expect("pack");
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .expect("land");
    let mut engine = MagicEngine::new(
        MatchId([7; 16]),
        [1; 32],
        pack.clone(),
        [(PlayerId(1), vec![land]), (PlayerId(2), vec![land])],
    )
    .expect("engine");
    let initial = engine.state().clone();
    engine.submit(
        MagicCommandMeta {
            match_id: MatchId([7; 16]),
            command_id: ClientCommandId(1),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: StateRevision(0),
            origin: CommandOrigin::Player,
        },
        MagicCommand::PassPriority,
    );
    let mut message =
        wire::ReplayLog::decode(encode_replay_bytes(&initial, engine.batches()).as_slice())
            .expect("wire replay");
    message.batches[0].events[0].kind = Some(wire::MagicEventKind { kind: None });
    assert_eq!(
        decode_replay_bytes(&message.encode_to_vec(), &pack)
            .expect_err("unknown event kind")
            .kind,
        crate::WireErrorKind::MissingField
    );
}
