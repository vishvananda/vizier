//! Public insertion edges and chooser-private order survive committed replay.
use super::*;
use crate::state::{LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder};
use crate::{RecipientHistoryBindings, RecipientKnowledgePublisher, ViewerProjection};

fn place(
    base: &MagicEngine,
    from: ZoneKind,
    order: &[usize],
    edge: LibraryEdge,
    permission: LibraryPlacementOrder,
) -> (MagicEngine, ZoneChangeBatch) {
    let mut game = base.clone();
    let objects = base.objects_in(base.location(from, Some(PlayerId(1))));
    let requests = order
        .iter()
        .map(|index| {
            ZoneChangeRequest::move_to(
                objects[*index],
                base.state.active_game_id(),
                base.location(ZoneKind::Library, Some(PlayerId(1))),
                match edge {
                    LibraryEdge::Top => RegionPlacement::Top,
                    LibraryEdge::Bottom => RegionPlacement::Bottom,
                },
                ObjectRole::ZoneCard,
            )
            .with_library_placement(LibraryPlacementEvidence {
                edge,
                order: permission,
            })
        })
        .collect::<Vec<_>>();
    let batch = game.zone_batch(&requests).unwrap();
    commit(&mut game, MagicEventKind::ZoneChanged(batch.clone()));
    (game, batch)
}

fn known_library(game: &MagicEngine) -> ZoneKnowledge {
    let cards = truth(game);
    let mut knowledge = ZoneKnowledge::new(library(), u32::try_from(cards.len()).unwrap()).unwrap();
    for (position, definition) in cards.into_iter().enumerate() {
        knowledge
            .apply(KnowledgeChange::Position {
                position: u32::try_from(position).unwrap(),
                definition,
            })
            .unwrap();
    }
    knowledge
}

fn history(base: &MagicEngine, current: &MagicEngine) -> crate::recipient::history::HistoryBatch {
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 7);
    let _ = base.project_with(&mut projection);
    let mut bindings = RecipientHistoryBindings::new(base, &projection).unwrap();
    bindings
        .capture_committed_batch(base, &mut projection, current.batches().last().unwrap())
        .unwrap()
}

#[test]
fn chosen_hand_returns_preserve_old_positions_without_disclosing_new_order() {
    let base = engine(&["9971", "9972", "9971", "9972", "9971"], 2);
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        let (first, first_batch) = place(
            &base,
            ZoneKind::Hand,
            &[0, 1],
            edge,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        );
        let (second, second_batch) = place(
            &base,
            ZoneKind::Hand,
            &[1, 0],
            edge,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        );
        let redacted = first
            .recipient_library_moves(PlayerId(2), &first_batch)
            .unwrap();
        assert_eq!(
            redacted,
            second
                .recipient_library_moves(PlayerId(2), &second_batch)
                .unwrap()
        );
        assert!(redacted.0.iter().all(|movement| matches!(
            movement.change,
            KnowledgeChange::Insert {
                disclosed: None,
                ..
            }
        )));
        let mut opponent = known_library(&base);
        apply(&mut opponent, &redacted);
        assert!(opponent.permits_order(&truth(&first)));
        assert!(opponent.permits_order(&truth(&second)));
        assert_eq!(opponent.record().positions.len(), 3);
        let mut own = known_library(&base);
        apply(
            &mut own,
            &first
                .recipient_library_moves(PlayerId(1), &first_batch)
                .unwrap(),
        );
        assert_eq!(own.record().positions.len(), 5);
        assert!(own.permits_order(&truth(&first)));
        assert!(!own.permits_order(&truth(&second)));
        let mut first_source = RecipientKnowledgePublisher::new(&base).unwrap();
        let mut second_source = first_source.clone();
        first_source.capture_to(&first).unwrap();
        second_source.capture_to(&second).unwrap();
        assert_eq!(
            first_source.knowledge(PlayerId(2)),
            second_source.knowledge(PlayerId(2))
        );
        assert_ne!(
            first_source.knowledge(PlayerId(1)),
            second_source.knowledge(PlayerId(1))
        );
        let replay =
            MagicEngine::production_replay(first.initial_state().clone(), first.batches()).unwrap();
        assert_eq!(replay, first.state);
    }
}

#[test]
fn publicly_known_returns_retain_membership_without_linking_the_chosen_order() {
    let mut base = engine(&["9971", "9972", "9971", "9972", "9971"], 0);
    for _ in 0..2 {
        move_card(
            &mut base,
            ZoneKind::Library,
            0,
            ZoneKind::Graveyard,
            RegionPlacement::Top,
        );
    }
    let (first, first_batch) = place(
        &base,
        ZoneKind::Graveyard,
        &[0, 1],
        LibraryEdge::Top,
        LibraryPlacementOrder::ChosenBy(PlayerId(1)),
    );
    let (second, second_batch) = place(
        &base,
        ZoneKind::Graveyard,
        &[1, 0],
        LibraryEdge::Top,
        LibraryPlacementOrder::ChosenBy(PlayerId(1)),
    );
    let redacted = first
        .recipient_library_moves(PlayerId(2), &first_batch)
        .unwrap();
    assert_eq!(
        redacted,
        second
            .recipient_library_moves(PlayerId(2), &second_batch)
            .unwrap()
    );
    assert_eq!(redacted.0.len(), 4);
    assert!(redacted.0[..2].iter().all(|movement| matches!(
        movement.change,
        KnowledgeChange::Insert {
            position: 0,
            disclosed: None
        }
    )));
    assert!(redacted.0[2..].iter().all(|movement| matches!(
        movement.change,
        KnowledgeChange::InsertedMembers { count: 1, .. }
    )));
    let mut knowledge = known_library(&base);
    apply(&mut knowledge, &redacted);
    assert_eq!(knowledge.record().minimum.values().sum::<u32>(), 5);
    assert_eq!(knowledge.record().positions.len(), 3);
    assert!(knowledge.permits_order(&truth(&first)));
    assert!(knowledge.permits_order(&truth(&second)));
    let first_history = history(&base, &first);
    assert!(!first_history.records.is_empty());
    assert_eq!(first_history, history(&base, &second));
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    let mut twin = source.clone();
    source.capture_to(&first).unwrap();
    twin.capture_to(&second).unwrap();
    assert_eq!(source.knowledge(PlayerId(2)), twin.knowledge(PlayerId(2)));
    let retained = source.knowledge(PlayerId(2)).unwrap();
    let restored = RecipientKnowledgePublisher::restore(&first, source.folds().cloned()).unwrap();
    assert_eq!(restored.knowledge(PlayerId(2)), Some(retained));
    let checkpoint = first
        .recipient_checkpoint(
            PlayerId(2),
            *retained.cursor(),
            RecipientKnowledgePublisher::location,
        )
        .unwrap()
        .with_knowledge(retained.clone())
        .unwrap();
    assert_eq!(
        checkpoint
            .knowledge()
            .library(PlayerId(1))
            .unwrap()
            .record()
            .minimum
            .values()
            .sum::<u32>(),
        2
    );
}

#[test]
fn public_order_is_visible_but_mixed_placement_groups_conceal_positions() {
    let mut base = engine(&["9971", "9972", "9971", "9972"], 0);
    for _ in 0..2 {
        move_card(
            &mut base,
            ZoneKind::Library,
            0,
            ZoneKind::Graveyard,
            RegionPlacement::Top,
        );
    }
    let (game, batch) = place(
        &base,
        ZoneKind::Graveyard,
        &[0, 1],
        LibraryEdge::Top,
        LibraryPlacementOrder::Public,
    );
    let own = game.recipient_library_moves(PlayerId(1), &batch).unwrap();
    assert_eq!(
        own,
        game.recipient_library_moves(PlayerId(2), &batch).unwrap()
    );
    assert!(own.0.iter().all(|movement| matches!(
        movement.change,
        KnowledgeChange::Insert {
            position: 0,
            disclosed: Some(_)
        }
    )));
    let mut mixed = batch;
    mixed.transitions[0].library_placement = None;
    assert!(
        game.recipient_library_moves(PlayerId(2), &mixed)
            .unwrap()
            .0
            .iter()
            .all(|movement| matches!(movement.change, KnowledgeChange::InsertUnpositioned { .. }))
    );
}

#[test]
fn an_entire_granted_hand_transfers_inventory_not_secret_return_order() {
    let mut base = engine(&["9971", "9972", "9971", "9972", "9971"], 2);
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    super::publisher::privacy::reveal_zone(&mut base, &mut source, ZoneKind::Hand);
    let before = source.knowledge(PlayerId(2)).unwrap();
    assert_eq!(before.hand(PlayerId(1)).unwrap().record().minimum.len(), 2);
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        let (first, _) = place(
            &base,
            ZoneKind::Hand,
            &[0, 1],
            edge,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        );
        let (second, _) = place(
            &base,
            ZoneKind::Hand,
            &[1, 0],
            edge,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        );
        let mut first_source = source.clone();
        let mut second_source = source.clone();
        first_source.capture_to(&first).unwrap();
        second_source.capture_to(&second).unwrap();
        let memory = first_source.knowledge(PlayerId(2)).unwrap();
        assert_eq!(Some(memory), second_source.knowledge(PlayerId(2)));
        let library = memory.library(PlayerId(1)).unwrap();
        assert_eq!(library.record().minimum.values().sum::<u32>(), 2);
        assert!(library.record().positions.is_empty());
        assert!(library.permits_order(&truth(&first)));
        assert!(library.permits_order(&truth(&second)));
        assert_eq!(memory.hand(PlayerId(1)).unwrap().record().count, 0);
        let restored =
            RecipientKnowledgePublisher::restore(&first, first_source.folds().cloned()).unwrap();
        assert_eq!(restored.knowledge(PlayerId(2)), Some(memory));
    }
}

#[test]
fn a_whole_hand_return_captures_grants_from_earlier_in_the_same_batch() {
    use crate::state::{
        Duration, EventTransaction, KnowledgeGrantId, KnowledgeMask, ObjectKnowledgeGrant,
    };
    let mut game = engine(&["9971", "9972", "9971", "9972", "9971"], 2);
    let base = game.clone();
    let mut source = RecipientKnowledgePublisher::new(&game).unwrap();
    let hand = game.objects_in(game.location(ZoneKind::Hand, Some(PlayerId(1))));
    let grants = hand
        .iter()
        .enumerate()
        .map(|(index, object)| ObjectKnowledgeGrant {
            id: KnowledgeGrantId(index as u64 + 100),
            game: game.state.active_game_id(),
            object: *object,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(504)),
            created_at: game.state.next_timestamp,
            duration: Duration::Permanent,
        })
        .collect();
    let reveal = MagicEventKind::ObjectKnowledgeGranted {
        observation: None,
        game: game.state.active_game_id(),
        viewer: PlayerId(2),
        grants,
    };
    let mut scratch = game.clone();
    let mut transaction = EventTransaction::new(&mut scratch.state, 4);
    let event = crate::game::command::boundary_event(
        transaction.state(),
        RulesSource::Rule(RuleTag(504)),
        crate::state::CauseRef::Rule(RuleTag(504)),
        None,
        reveal.clone(),
    );
    transaction.stage(&event).unwrap();
    transaction.persist_slice();
    let (_, movement) = place(
        &scratch,
        ZoneKind::Hand,
        &[0, 1],
        LibraryEdge::Top,
        LibraryPlacementOrder::ChosenBy(PlayerId(1)),
    );
    let meta = MagicCommandMeta {
        match_id: game.match_id(),
        actor: ActorId(1),
        player: PlayerId(1),
        command_id: ClientCommandId(100),
        base_revision: game.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = game.commit(
        meta,
        RulesSource::Rule(RuleTag(504)),
        vec![reveal, MagicEventKind::ZoneChanged(movement)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let records = base
        .capture_recipient_knowledge_batch(PlayerId(2), game.batches().last().unwrap())
        .unwrap();
    let mut expected = source.knowledge(PlayerId(2)).unwrap().clone();
    let cursor = expected.cursor().record();
    let header =
        crate::recipient::ObservationHeader::for_payload(cursor.scope, cursor.head, &records)
            .unwrap();
    expected.apply_batch(header, &records).unwrap();
    source.capture_to(&game).unwrap();
    assert_eq!(source.knowledge(PlayerId(2)), Some(&expected));
    let library = expected.library(PlayerId(1)).unwrap();
    assert_eq!(library.record().minimum.values().sum::<u32>(), 2);
    assert!(library.record().positions.is_empty());
    assert!(library.permits_order(&truth(&game)));
}

#[test]
fn a_secret_subset_has_no_per_object_grant_transfer_evidence() {
    let mut base = engine(&["9971", "9972", "9971", "9972", "9971"], 2);
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    super::publisher::privacy::reveal_zone(&mut base, &mut source, ZoneKind::Hand);
    for order in [&[0][..], &[1][..]] {
        let (_, batch) = place(
            &base,
            ZoneKind::Hand,
            order,
            LibraryEdge::Top,
            LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        );
        assert!(
            crate::game::recipient_knowledge_stream::transfer_departures(
                &base,
                PlayerId(2),
                &MagicEventKind::ZoneChanged(batch),
            )
            .is_empty()
        );
    }
}

#[test]
fn a_whole_hand_return_preserves_expired_reveal_membership() {
    use crate::state::{Duration, KnowledgeGrantId, KnowledgeMask, ObjectKnowledgeGrant};

    let mut base = engine(&["9971", "9972", "9971", "9972", "9971"], 2);
    let mut source = RecipientKnowledgePublisher::new(&base).unwrap();
    let grants = base
        .objects_in(base.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .enumerate()
        .map(|(index, object)| ObjectKnowledgeGrant {
            id: KnowledgeGrantId(index as u64 + 100),
            game: base.state.active_game_id(),
            object: *object,
            facts: KnowledgeMask::ALL,
            source: RulesSource::Rule(RuleTag(504)),
            created_at: base.state.next_timestamp,
            duration: Duration::UntilEvent(vizier_core::EventSeq(base.state.next_event.0 + 1)),
        })
        .collect();
    let reveal = MagicEventKind::ObjectKnowledgeGranted {
        observation: None,
        game: base.state.active_game_id(),
        viewer: PlayerId(2),
        grants,
    };
    commit(&mut base, reveal);
    source.capture_to(&base).unwrap();
    let expiration = MagicEventKind::LifeChanged {
        game: base.state.active_game_id(),
        player: PlayerId(1),
        before: 20.into(),
        after: 19.into(),
    };
    commit(&mut base, expiration);
    source.capture_to(&base).unwrap();
    let remembered = source
        .knowledge(PlayerId(2))
        .unwrap()
        .hand(PlayerId(1))
        .unwrap()
        .record()
        .minimum
        .clone();
    assert_eq!(remembered.values().sum::<u32>(), 2);
    assert!(
        base.objects_in(base.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .all(|object| base
                .retained_recipient_definition(PlayerId(2), *object)
                .is_none())
    );
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        let mut expected = None;
        for order in [[0, 1], [1, 0]] {
            let (game, _) = place(
                &base,
                ZoneKind::Hand,
                &order,
                edge,
                LibraryPlacementOrder::ChosenBy(PlayerId(1)),
            );
            let mut publisher = source.clone();
            publisher.capture_to(&game).unwrap();
            let knowledge = publisher.knowledge(PlayerId(2)).unwrap();
            let library = knowledge.library(PlayerId(1)).unwrap();
            assert_eq!(library.record().minimum, remembered);
            assert!(library.record().positions.is_empty());
            assert!(library.permits_order(&truth(&game)));
            assert_eq!(knowledge.hand(PlayerId(1)).unwrap().record().count, 0);
            if let Some(expected) = &expected {
                assert_eq!(knowledge, expected);
            } else {
                expected = Some(knowledge.clone());
            }
            let restored =
                RecipientKnowledgePublisher::restore(&game, publisher.folds().cloned()).unwrap();
            assert_eq!(restored.knowledge(PlayerId(2)), Some(knowledge));
        }
    }
}
