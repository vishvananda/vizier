use super::test_support::{BEARS, CARDS, setup_battlefield_with_pack};
use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::state::{
    HistoryFactKind, LastKnownId, MagicEventKind, ObjectRole, PerformedKeywordAction,
    RegionPlacement, Representation, RuleTag, RulesSource, VisibilityScope, ZoneChangeRequest,
    ZoneKind,
};

fn death() -> (MagicEngine, LastKnownId) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let (mut engine, _, driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"history-privacy1"), pack, &[BEARS], &[]);
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            first[0],
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let id = batch.transitions[0].last_known.id;
    let meta = driver.meta(&engine, PlayerId(1));
    assert!(matches!(
        engine.commit(
            meta,
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ),
        MagicOutcome::Committed(_)
    ));
    (engine, id)
}

fn died(engine: &MagicEngine, viewer: PlayerId) -> Vec<VisibleHistoryObject> {
    engine
        .project(viewer)
        .history
        .into_iter()
        .filter_map(|fact| {
            if let HistoryFactKind::Died { creature, .. } = fact.kind {
                Some(creature)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn death_history_forgets_the_arrival_when_it_leaves_the_graveyard() {
    let (mut engine, _) = death();
    let owner = PlayerId(1);
    let graveyard = engine.location(ZoneKind::Graveyard, Some(owner));
    let [arrival] = engine.objects_in(graveyard) else {
        panic!("one graveyard arrival");
    };
    let arrival = *arrival;
    let receipts =
        super::turn_history::death_receipts_this_turn(engine.rules_query()).collect::<Vec<_>>();
    assert!(
        matches!(receipts.as_slice(), [(_, [crate::state::ObjectReference::Live(received)])] if *received == arrival)
    );
    let mut driver = super::test_support::Driver::new();
    driver.next_command = 101;
    let mut current = arrival;
    for destination in [engine.location(ZoneKind::Exile, None), graveyard] {
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                current,
                engine.state.active_game_id(),
                destination,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        current = batch.transitions[0].successors[0].object.id;
        assert!(matches!(
            engine.commit(
                driver.meta(&engine, owner),
                RulesSource::Rule(RuleTag(998)),
                vec![MagicEventKind::ZoneChanged(batch)],
            ),
            MagicOutcome::Committed(_)
        ));
        driver.next_command += 1;
    }
    assert_ne!(current, arrival);
    assert_eq!(engine.rules_query().objects_in(graveyard), &[current]);
    assert!(
        super::turn_history::death_receipts_this_turn(engine.rules_query())
            .all(|(_, arrivals)| arrivals.is_empty())
    );
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(1));
}

#[test]
fn history_keeps_public_face_down_occurrences_without_disclosing_their_faces() {
    let (mut engine, id) = death();
    let expected = engine
        .state
        .last_known
        .get(id)
        .unwrap()
        .object
        .representation
        .card_like()
        .unwrap()
        .card_definition();
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        let Representation::CardLike(card) = &mut snapshot.object.representation else {
            panic!("card")
        };
        card.face.face_down = Some(RuleTag(1));
    });
    assert_eq!(
        died(&engine, PlayerId(1)),
        vec![VisibleHistoryObject {
            handle: None,
            card: expected
        }]
    );
    assert_eq!(
        died(&engine, PlayerId(2)),
        vec![VisibleHistoryObject {
            handle: None,
            card: None
        }]
    );
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(1));
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.compacted_serialization_record().unwrap(),
    )
    .unwrap();
    assert_eq!(died(&restored, PlayerId(2)), died(&engine, PlayerId(2)));
}

#[test]
fn history_checks_retained_scope_before_disclosing_definitions_or_occurrences() {
    let (mut engine, id) = death();
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = VisibilityScope::Players(vec![PlayerId(1)]);
    });
    assert_eq!(died(&engine, PlayerId(1)).len(), 1);
    assert!(died(&engine, PlayerId(2)).is_empty());
    let snapshot = engine.state.last_known.get(id).unwrap();
    assert!(engine.retained_definition(PlayerId(2), snapshot).is_none());
    assert!(engine.retained_definition(PlayerId(99), snapshot).is_none());
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = VisibilityScope::Private;
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert!(died(&engine, viewer).is_empty());
        assert!(
            engine
                .semantic_reference_graph(viewer)
                .unwrap()
                .rules_history
                .iter()
                .all(|fact| !matches!(fact.kind, HistoryFactKind::Died { .. }))
        );
    }
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(1));
}

#[test]
fn source_bindings_refuse_private_snapshots_and_epoch_changes_atomically() {
    use crate::recipient::history::HistoryStart;
    let (mut engine, id) = death();
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 7);
    let _ = engine.project_with(&mut projection);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    bindings
        .baseline(&engine, &projection, HistoryStart::Turn)
        .unwrap();
    let last = engine.batches.last().unwrap();
    let event = last
        .events
        .iter()
        .find_map(|event| {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                Some(MagicEventKind::ZoneChanged(batch.clone()))
            } else {
                None
            }
        })
        .unwrap();
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = VisibilityScope::Private;
    });
    let before = bindings.clone();
    let before_view = projection.clone();
    assert_eq!(
        bindings.capture_event(&engine, &mut projection, &event),
        Err(HistorySourceError::UnavailableEvidence)
    );
    assert_eq!(bindings, before);
    assert_eq!(projection, before_view);
    assert!(bindings.snapshot(id).is_none());
    projection.rotate();
    assert_eq!(
        bindings.capture_event(&engine, &mut projection, &event),
        Err(HistorySourceError::Epoch)
    );
    assert_eq!(bindings, before);
}

#[test]
fn native_checkpoints_refuse_missing_required_snapshot_disclosure_atomically() {
    let (mut engine, id) = death();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::for_player_view(viewer, 17);
        let source = RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection)
            .expect("public death checkpoint");
        assert!(source.bindings().snapshot(id).is_some());
    }
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = VisibilityScope::Players(vec![PlayerId(1)]);
    });
    let mut permitted = ViewerProjection::for_player_view(PlayerId(1), 17);
    assert!(RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut permitted).is_ok());
    let mut denied = ViewerProjection::for_player_view(PlayerId(2), 17);
    let before = denied.clone();
    assert!(matches!(
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut denied),
        Err(HistorySourceError::UnavailableEvidence)
    ));
    assert_eq!(denied, before);
    std::sync::Arc::make_mut(&mut engine.state.last_known).edit(id, |snapshot| {
        snapshot.visibility = VisibilityScope::Private;
    });
    for viewer in [PlayerId(1), PlayerId(2)] {
        let mut projection = ViewerProjection::for_player_view(viewer, 17);
        let before = projection.clone();
        assert!(matches!(
            RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection),
            Err(HistorySourceError::UnavailableEvidence)
        ));
        assert_eq!(projection, before);
    }
}

#[test]
fn marker_source_uses_ancestry_and_rejects_forward_or_wrong_rule_links() {
    let (engine, _) = death();
    let content: (_, _, &crate::state::CharacteristicRules) = (
        &engine.state,
        engine.card_pack(),
        &engine.characteristic_rules,
    );
    let mut events = engine.batches.last().unwrap().events.clone();
    let index = events
        .iter()
        .position(|event| {
            matches!(
                event.kind,
                MagicEventKind::RulesHistoryChanged { .. }
                    | MagicEventKind::RulesHistoryAppended { .. }
            )
        })
        .unwrap();
    let source =
        super::rules_history_source_event::source_for_marker(content, &events, index).unwrap();
    assert!(matches!(source.kind, MagicEventKind::ZoneChanged(_)));
    assert!(source.sequence < events[index].sequence);
    let original = events[index].provenance.clone();
    events[index].provenance.parent = Some(events[index].sequence);
    assert!(
        super::rules_history_source_event::source_for_marker(content, &events, index).is_none()
    );
    events[index].provenance = original;
    events[index].provenance.source = RulesSource::Rule(RuleTag(999));
    assert!(
        super::rules_history_source_event::source_for_marker(content, &events, index).is_none()
    );
}

/// A pack whose cards ask about each action, so that history keeps them all.
#[test]
fn each_keyword_action_that_history_keeps_is_the_source_of_its_marker() {
    let (engine, ..) = setup_battlefield_with_pack(
        MatchId(*b"history-actions1"),
        super::test_support::supported_playtest_pack(),
        &[],
        &[],
    );
    let content: (_, _, &crate::state::CharacteristicRules) = (
        &engine.state,
        engine.card_pack(),
        &engine.characteristic_rules,
    );
    for action in (0..=u32::from(u8::MAX)).filter_map(PerformedKeywordAction::from_tag) {
        for amount in [1, 6] {
            let event = MagicEventKind::KeywordActionPerformed {
                game: engine.state.active_game_id(),
                player: PlayerId(1),
                action,
                amount,
                object: None,
                other: None,
            };
            let mut kept = super::turn_history::GameObservations::default();
            super::player_facts::looks(&engine.state, &event, &mut kept);
            super::event_tallies::die_rolls(&engine.state, &event, &mut kept);
            assert_eq!(
                !kept.is_empty(),
                super::rules_history_source_event::records_history(content, &event),
                "{action:?} {amount}"
            );
        }
    }
}
