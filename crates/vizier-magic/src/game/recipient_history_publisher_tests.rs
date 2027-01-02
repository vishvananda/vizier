use super::*;
use crate::game::test_support::{BEARS, CARDS, Driver};
use crate::recipient::history::{HistoryStart, MAX_HISTORY_RECORDS};
use crate::recipient::{ObservationCursor, Position};
use crate::state::{MagicEventKind, RuleTag, RulesSource};
use crate::{CardPack, MagicOutcome};
use vizier_core::{Hash256, MatchId, PlayerId};

fn initial() -> (MagicEngine, RecipientHistoryPublisher, ViewerProjection) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let bear = pack.id_for_oracle(BEARS).unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([185; 16]),
        [185; 32],
        pack,
        [(PlayerId(1), vec![bear; 60]), (PlayerId(2), vec![bear; 60])],
        2,
    )
    .unwrap();
    assert!(engine.active_game().rules_history.facts.is_empty());
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let _ = engine.project_with(&mut projection);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let baseline = bindings
        .baseline(&engine, &projection, HistoryStart::Game)
        .unwrap();
    let cursor = ObservationCursor::new(
        bindings.stream_scope().0,
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let fold =
        RulesHistoryFold::from_baselines(cursor, 7, baseline.players.clone(), vec![baseline])
            .unwrap();
    let publisher = RecipientHistoryPublisher::new(&engine, &projection, bindings, fold).unwrap();
    (engine, publisher, projection)
}

/// A public change that is no fact of the turn's history.
fn mana(engine: &mut MagicEngine, driver: &mut Driver) {
    let before = engine.player(PlayerId(1)).unwrap().mana.clone();
    let mut after = before.clone();
    after.push(crate::state::ManaUnit {
        kind: crate::state::ManaKind::Blue,
        amount: 1_i64.into(),
        source: crate::state::ObjectReference::Live(vizier_core::ObjectId::from_parts(1, 1)),
        produced_by: vizier_core::EventSeq(0),
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: crate::state::ManaExpiry::Never,
    });
    let event = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: PlayerId(1),
        before,
        after,
    };
    assert!(matches!(
        engine.commit(
            driver.meta(engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(998)),
            vec![event]
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
}

#[test]
fn source_retains_no_journal_and_empty_commits_do_not_count_as_evidence() {
    let (mut engine, mut publisher, mut projection) = initial();
    let initial_fold = publisher.fold.clone();
    mana(&mut engine, &mut Driver::new());
    assert!(
        publisher
            .capture_to(&engine, &mut projection)
            .unwrap()
            .is_empty()
    );
    assert_eq!(publisher.fold, initial_fold);
    assert_eq!(publisher.replay.state, engine.state);
    assert!(publisher.replay.batches.is_empty());
    assert!(publisher.replay.idempotency.is_empty());
    assert!(publisher.replay.in_flight.is_none());
    assert!(publisher.replay.boundary_work.is_none());
    assert!(
        publisher
            .capture_to(&engine, &mut projection)
            .unwrap()
            .is_empty()
    );
}

/// The opponent saw the card in the hand, but its last known information
/// there stays with its owner. The history goes on, as it never named it.
#[test]
fn a_card_shown_in_a_hand_can_leave_it() {
    use crate::state::{
        Duration, KnowledgeGrantId, KnowledgeMask, ObjectKnowledgeGrant, ObjectRole,
        RegionPlacement, ZoneChangeRequest, ZoneKind,
    };
    let (mut engine, _, _) = initial();
    let mut driver = Driver::new();
    let mut commit = |engine: &mut MagicEngine, event| {
        let meta = driver.meta(engine, PlayerId(1));
        let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(998)), vec![event]);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        driver.next_command += 1;
    };
    let game = engine.state.active_game_id();
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let reveal = MagicEventKind::ObjectKnowledgeGranted {
        observation: None,
        game,
        viewer: PlayerId(2),
        grants: vec![ObjectKnowledgeGrant {
            id: KnowledgeGrantId(engine.state.next_event.0 + 1),
            game,
            object: card,
            // Less than the whole record, which then stays with its owner.
            facts: KnowledgeMask(
                KnowledgeMask::EXISTENCE.0
                    | KnowledgeMask::DEFINITION.0
                    | KnowledgeMask::CHARACTERISTICS.0,
            ),
            source: RulesSource::Rule(RuleTag(998)),
            created_at: engine.state.next_timestamp,
            duration: Duration::Permanent,
        }],
    };
    commit(&mut engine, reveal);
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 9);
    let _ = engine.project_with(&mut projection);
    assert!(projection.issued_handle(card).is_some());
    let mut publisher =
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection).unwrap();

    let played = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            card,
            game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let snapshot = played.transitions[0].last_known.id;
    commit(&mut engine, MagicEventKind::ZoneChanged(played));
    assert!(
        engine
            .recipient_retained_state(PlayerId(2), snapshot)
            .is_none()
    );
    publisher.capture_to(&engine, &mut projection).unwrap();
    assert_eq!(publisher.replay.state, engine.state);
}

#[test]
fn gaps_rollbacks_bad_hashes_and_tail_bounds_leave_the_source_unchanged() {
    let (base, publisher, projection) = initial();
    let mut next = base.clone();
    mana(&mut next, &mut Driver::new());
    let mut gap = next.clone();
    gap.batches.clear();
    let mut hash = next.clone();
    hash.batches.last_mut().unwrap().state_hash = Hash256::ZERO;
    let mut oversized = next.clone();
    oversized.batches.resize(
        super::super::MAX_PLAYER_VIEW_HISTORY_BATCHES + 1,
        next.batches[0].clone(),
    );
    let mut events = next.clone();
    let first = events.batches[0].events[0].clone();
    events.batches[0]
        .events
        .resize(MAX_HISTORY_RECORDS + 1, first);
    for (bad, error) in [
        (&gap, HistorySourceError::Position),
        (&hash, HistorySourceError::Position),
        (&oversized, HistorySourceError::Bound),
        (&events, HistorySourceError::Bound),
    ] {
        let mut owner = publisher.clone();
        let mut staged = projection.clone();
        assert_eq!(owner.capture_to(bad, &mut staged), Err(error));
        assert_eq!(owner.fold, publisher.fold);
        assert_eq!(owner.bindings, publisher.bindings);
        assert_eq!(owner.replay.state, publisher.replay.state);
        assert_eq!(staged, projection);
    }
    let mut owner = publisher;
    let mut staged = projection;
    owner.capture_to(&next, &mut staged).unwrap();
    let before = (owner.fold.clone(), owner.bindings.clone(), staged.clone());
    assert_eq!(
        owner.capture_to(&base, &mut staged),
        Err(HistorySourceError::Position)
    );
    assert_eq!((owner.fold, owner.bindings, staged), before);
}

#[test]
fn concealment_requires_a_fresh_source_not_an_implicit_checkpoint_reset() {
    let (mut engine, mut publisher, mut projection) = initial();
    let shuffle = crate::game::shuffle::library_event(&engine.state, PlayerId(2)).unwrap();
    assert!(matches!(
        engine.commit(
            Driver::new().meta(&engine, PlayerId(2)),
            RulesSource::Rule(RuleTag(998)),
            vec![shuffle]
        ),
        MagicOutcome::Committed(_)
    ));
    let before = (
        publisher.fold.clone(),
        publisher.bindings.clone(),
        projection.clone(),
    );
    assert_eq!(
        publisher.capture_to(&engine, &mut projection),
        Err(HistorySourceError::Epoch)
    );
    assert_eq!((publisher.fold, publisher.bindings, projection), before);
    let mut fresh_projection = ViewerProjection::for_player_view(PlayerId(1), 11);
    let mut fresh =
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut fresh_projection)
            .expect("trusted fresh namespace after concealment");
    assert_eq!(fresh_projection.epoch(), 11);
    assert!(
        fresh
            .capture_to(&engine, &mut fresh_projection)
            .unwrap()
            .is_empty()
    );
    assert_eq!(fresh.replay.state, engine.state);
    assert!(fresh.replay.batches.is_empty());
}

#[test]
fn repeated_mulligan_rotates_before_capturing_known_library_departures() {
    use crate::game::{MagicCommand, mulligan};
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let bear = pack.id_for_oracle(BEARS).unwrap();
    let topology = crate::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20.into(),
    );
    let mut engine = MagicEngine::new_complete_with_topology(
        MatchId([185; 16]),
        [185; 32],
        pack,
        &topology,
        vec![(PlayerId(1), vec![bear; 60]), (PlayerId(2), vec![bear; 60])],
        2,
    )
    .unwrap();
    let player = mulligan::next_player(&engine).unwrap();
    let other = engine.next_player(player);
    let mut driver = Driver::new();
    driver.commit(&mut engine, player, MagicCommand::Mulligan);
    driver.commit(&mut engine, other, MagicCommand::KeepOpeningHand);
    let decision = engine.pending_object_group_decision().unwrap();
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        objects: vec![decision.candidates[0]],
    };
    let cursor = engine.in_flight.as_ref().unwrap();
    let mut meta = driver.meta(&engine, decision.player);
    meta.command_id = cursor.meta.command_id;
    meta.base_revision = cursor.meta.base_revision;
    let outcome = engine.submit(meta, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.player(player).unwrap().opening_hand.mulligans_taken,
        1
    );
    let mut projection = ViewerProjection::for_player_view(player, 13);
    let mut publisher =
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection).unwrap();
    let _ = engine.project_with(&mut projection);
    let before = (
        publisher.fold.clone(),
        publisher.bindings.clone(),
        publisher.replay.state.clone(),
        projection.clone(),
    );
    driver.commit(&mut engine, player, MagicCommand::Mulligan);
    assert_eq!(
        publisher.capture_to(&engine, &mut projection),
        Err(HistorySourceError::Epoch)
    );
    assert_eq!(
        (
            publisher.fold,
            publisher.bindings,
            publisher.replay.state,
            projection
        ),
        before
    );
    let mut fresh_projection = ViewerProjection::for_player_view(player, 19);
    let mut fresh =
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut fresh_projection)
            .expect("new owner retains the accepted second mulligan");
    assert!(
        fresh
            .capture_to(&engine, &mut fresh_projection)
            .unwrap()
            .is_empty()
    );
    assert_eq!(fresh.replay.state, engine.state);
    assert_eq!(
        engine.player(player).unwrap().opening_hand.mulligans_taken,
        2
    );
    assert_eq!(engine.pending_object_group_decision().unwrap().minimum, 2);
}

#[test]
fn native_checkpoint_fact_bounds_do_not_install_partial_handles() {
    use crate::recipient::history::MAX_HISTORY_FACTS;
    use crate::state::{HistoryFact, HistoryFactKind, HistorySpan};
    let (mut engine, _, _) = initial();
    let game = engine.state.active_game_id();
    // Synthetic malformed input exercises the bound, not replay parity.
    let fact = HistoryFact {
        flow: engine.active_flow_id(),
        turn: engine.active_flow().turn.turn,
        span: HistorySpan::Game,
        kind: HistoryFactKind::TurnEnded {
            player: PlayerId(1),
        },
    };
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .rules_history
        .facts = crate::state::HistoryFacts::from(vec![fact; MAX_HISTORY_FACTS + 1]);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 17);
    let before = projection.clone();
    assert!(matches!(
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection),
        Err(HistorySourceError::Bound)
    ));
    assert_eq!(projection, before);
}
