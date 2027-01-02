use super::{HistorySourceError, MagicEngine, RecipientHistoryBindings, ViewerProjection};
use crate::game::test_support::{BEARS, CARDS, setup_battlefield_with_pack};
use crate::recipient::history::{HistoryRecord, HistoryStart, MAX_HISTORY_RECORDS};
use crate::state::{
    CommittedBatch, MagicEventKind, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind,
};
use crate::{CardPack, MagicOutcome};
use vizier_core::{Hash256, MatchId, PlayerId};

fn death() -> (MagicEngine, CommittedBatch) {
    let (mut engine, _, driver, first, _) = setup_battlefield_with_pack(
        MatchId(*b"hist-capture-001"),
        CardPack::from_json_lines(CARDS).unwrap(),
        &[BEARS],
        &[],
    );
    let base = engine.clone();
    let change = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            first[0],
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PlayerId(1)),
            crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(change)],
        ),
        MagicOutcome::Committed(_)
    ));
    (base, engine.batches.last().unwrap().clone())
}

fn source(base: &MagicEngine) -> (RecipientHistoryBindings, ViewerProjection) {
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 7);
    let _ = base.project_with(&mut projection);
    let mut bindings = RecipientHistoryBindings::new(base, &projection).unwrap();
    bindings
        .baseline(base, &projection, HistoryStart::Game)
        .unwrap();
    (bindings, projection)
}

#[test]
fn invalid_batch_hash_and_replay_leave_source_and_projection_unchanged() {
    let (base, valid) = death();
    let base_hash = base.state.canonical_hash();
    let (mut bindings, mut projection) = source(&base);
    let prior_bindings = bindings.clone();
    let prior_projection = projection.clone();
    let mut bad_hash = valid.clone();
    bad_hash.state_hash = Hash256::ZERO;
    let mut bad_cursor = valid.clone();
    bad_cursor.events.last_mut().unwrap().sequence.0 += 1;
    let mut bad_revision = valid.clone();
    bad_revision.base_revision.0 += 1;
    for (batch, expected) in [
        (bad_hash, HistorySourceError::Position),
        (bad_cursor, HistorySourceError::Engine),
        (bad_revision, HistorySourceError::Position),
    ] {
        assert_eq!(
            bindings.capture_committed_batch(&base, &mut projection, &batch),
            Err(expected)
        );
        assert_eq!(bindings, prior_bindings);
        assert_eq!(projection, prior_projection);
    }
    let captured = bindings
        .capture_committed_batch(&base, &mut projection, &valid)
        .unwrap();
    assert!(!captured.records.is_empty());
    assert_ne!(bindings, prior_bindings);
    assert_eq!(base.state.canonical_hash(), base_hash);
    assert_ne!(base_hash, valid.state_hash);
}

#[test]
fn oversized_native_batch_refuses_before_replay_or_binding() {
    let (base, mut batch) = death();
    let (mut bindings, mut projection) = source(&base);
    let before = (bindings.clone(), projection.clone());
    batch
        .events
        .resize(MAX_HISTORY_RECORDS + 1, batch.events[0].clone());
    assert_eq!(
        bindings.capture_committed_batch(&base, &mut projection, &batch),
        Err(HistorySourceError::Bound)
    );
    assert_eq!((bindings, projection), before);
}

#[test]
fn shuffle_rotations_cannot_install_old_stream_bindings() {
    let (base, _) = death();
    let mut engine = base.clone();
    let shuffle = crate::game::shuffle::library_event(&engine.state, PlayerId(2)).unwrap();
    let driver = crate::game::test_support::Driver::new();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PlayerId(2)),
            crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
            vec![shuffle],
        ),
        MagicOutcome::Committed(_)
    ));
    let (mut bindings, mut projection) = source(&base);
    let before = (bindings.clone(), projection.clone());
    assert_eq!(
        bindings.capture_committed_batch(&base, &mut projection, engine.batches.last().unwrap()),
        Err(HistorySourceError::Epoch)
    );
    assert_eq!((bindings, projection), before);
}

#[test]
fn private_work_history_does_not_describe_the_issued_committed_view() {
    let (base, batch) = death();
    let mut engine = base.clone();
    engine.set_work_budget(1).unwrap();
    let life = MagicEventKind::LifeChanged {
        game: engine.state.active_game_id(),
        player: PlayerId(2),
        before: engine.player(PlayerId(2)).unwrap().life,
        after: vizier_core::CheckedI64::ZERO,
    };
    let outcome = engine.commit(
        crate::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: batch.command,
            actor: batch.actor,
            player: PlayerId(1),
            base_revision: batch.base_revision,
            origin: batch.origin,
        },
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![batch.events[0].kind.clone(), life],
    );
    assert!(matches!(outcome, MagicOutcome::WorkYield(_)), "{outcome:?}");
    let work = engine.boundary_work.as_ref().unwrap();
    assert!(work.events.iter().any(|event| matches!(
        event.kind,
        MagicEventKind::RulesHistoryChanged { .. } | MagicEventKind::RulesHistoryAppended { .. }
    )));
    assert!(
        work.working_state
            .active_instance()
            .rules_history
            .facts
            .iter()
            .any(|fact| matches!(fact.kind, crate::state::HistoryFactKind::Died { .. }))
    );
    assert_eq!(engine.state.canonical_hash(), base.state.canonical_hash());
    assert!(engine.batches.is_empty());
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert!(
            !engine
                .project(viewer)
                .history
                .iter()
                .any(|fact| matches!(fact.kind, crate::state::HistoryFactKind::Died { .. }))
        );
    }
}

/// The event keeps the damage, not its excess, which is read before it (rule
/// 120.10). A board that forgets it cannot agree with the history kept.
#[test]
fn a_capture_reads_the_excess_of_damage_as_the_engine_did() {
    use crate::state::{
        DamageEvent, DamageRecipient, DamageSourceAssignment, GameInt, Happening,
        HistoryObservationKind, ObjectReference,
    };
    const COUNTER: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004473","name":"Generic Excess Counter","layout":"normal","type_line":"Creature","oracle_text":"Whenever this creature deals damage to a creature, if that creature was dealt excess damage this turn, that creature's controller sacrifices a noncreature, nonland permanent.","power":"1","toughness":"4"}"#;
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{COUNTER}")).unwrap();
    assert!(pack.records_excess_amounts());
    let (mut engine, _, driver, _, bears) =
        setup_battlefield_with_pack(MatchId(*b"hist-excess-0001"), pack, &[], &[BEARS]);
    let base = engine.clone();
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(bears[0]),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Object {
                object: bears[0],
                amount: GameInt::new(5),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    };
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![MagicEventKind::DamageDealt(damage)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let (mut bindings, mut projection) = source(&base);
    let captured = bindings
        .capture_committed_batch(&base, &mut projection, engine.batches.last().unwrap())
        .unwrap();
    let excess = captured
        .records
        .iter()
        .filter_map(|record| match record {
            HistoryRecord::Observed(observed) => Some(&observed.kind),
            HistoryRecord::FlowOpened(_) => None,
        })
        .filter_map(|kind| match kind {
            HistoryObservationKind::Happened {
                happening: Happening::ExcessDamaged(amount),
                ..
            } => Some(*amount),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(excess, [3]);
}

#[test]
fn acquisition_marker_requires_primitive_control_change() {
    use crate::game::control_continuity::acquisition;
    use crate::state::{HistoryFactKind, HistoryObservationKind, ObjectReference};

    let base_pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut catalog = base_pack.catalog().clone();
    catalog
        .programs
        .push(vizier_content_magic::source_control_damage_program(2));
    let pack = CardPack::from_compiled_catalog(
        catalog,
        base_pack.ruleset().clone(),
        base_pack.canonical_hash(),
    )
    .unwrap();
    let (mut engine, _, driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"hist-acquire-001"), pack, &[BEARS], &[]);
    let object = first[0];
    let base = engine.clone();
    let ObjectRole::Permanent(unchanged) = &engine.state.objects().get(object).unwrap().role else {
        panic!("bear on battlefield");
    };
    let mut changed = unchanged.clone();
    changed.base_controller = PlayerId(2);
    changed.controlled_since = engine.state.next_timestamp;
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
        vec![MagicEventKind::PermanentChanged {
            object,
            before: unchanged.clone(),
            after: changed,
            tapped_by: None,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        acquisition::acquired_this_turn(
            engine.rules_query(),
            &ObjectReference::Live(object),
            PlayerId(1)
        ),
        Some(false)
    );
    assert_eq!(
        acquisition::acquired_this_turn(
            engine.rules_query(),
            &ObjectReference::Live(object),
            PlayerId(2)
        ),
        Some(true)
    );
    assert_eq!(
        acquisition::acquired_this_turn(
            engine.rules_query(),
            &ObjectReference::Live(object),
            PlayerId(3)
        ),
        None
    );

    let batch = engine.batches.last().unwrap();
    let mut priority_only = batch.events[0].clone();
    priority_only.kind = MagicEventKind::PriorityChanged {
        game: base.state.active_game_id(),
        flow: base.active_flow_id(),
        before: base.active_flow().priority.clone(),
        after: base.active_flow().priority.clone(),
    };
    crate::state::profile::begin_transition_counts();
    let direct = acquisition::scope::before(
        &base.state,
        base.card_pack(),
        &base.characteristic_rules,
        &batch.events[0],
    );
    let cursor = acquisition::scope::before(
        &base.state,
        base.card_pack(),
        &base.characteristic_rules,
        &priority_only,
    );
    let counts = crate::state::profile::finish_transition_counts();
    assert!(matches!(
        direct.unwrap(),
        Some(acquisition::scope::Before::Explicit(_))
    ));
    assert!(cursor.unwrap().is_none());
    assert_eq!(counts.characteristic_controller_derivations, 0);
    let (bindings, projection) = source(&base);
    let mut missing = batch.clone();
    missing
        .events
        .retain(|event| !acquisition::is_marker(event));
    let mut missing_bindings = bindings.clone();
    let mut missing_projection = projection.clone();
    assert_eq!(
        missing_bindings.capture_committed_batch(&base, &mut missing_projection, &missing),
        Err(HistorySourceError::UnavailableEvidence)
    );
    assert_eq!(missing_bindings, bindings);
    assert_eq!(missing_projection, projection);
    let mut forged = batch.clone();
    let marker = forged
        .events
        .iter_mut()
        .find(|event| acquisition::is_marker(event))
        .unwrap();
    match &mut marker.kind {
        MagicEventKind::RulesHistoryChanged { after, .. } => {
            let mut updated: Vec<_> = after.facts.iter().cloned().collect();
            let receipt = updated
                .iter_mut()
                .find(|fact| matches!(fact.kind, HistoryFactKind::PermanentAcquired { .. }))
                .unwrap();
            let HistoryFactKind::PermanentAcquired { controller, .. } = &mut receipt.kind else {
                unreachable!();
            };
            *controller = PlayerId(1);
            after.facts = crate::state::HistoryFacts::from(updated);
        }
        MagicEventKind::RulesHistoryAppended { added, .. } => {
            let receipt = added
                .iter_mut()
                .find(|fact| matches!(fact.kind, HistoryFactKind::PermanentAcquired { .. }))
                .unwrap();
            let HistoryFactKind::PermanentAcquired { controller, .. } = &mut receipt.kind else {
                unreachable!();
            };
            *controller = PlayerId(1);
        }
        _ => panic!("acquisition marker must change rules history"),
    }
    let mut forged_bindings = bindings.clone();
    let mut forged_projection = projection.clone();
    assert_eq!(
        forged_bindings.capture_committed_batch(&base, &mut forged_projection, &forged),
        Err(HistorySourceError::UnavailableEvidence)
    );
    assert_eq!(forged_bindings, bindings);
    assert_eq!(forged_projection, projection);

    let records = forged_bindings
        .capture_committed_batch(&base, &mut forged_projection, batch)
        .unwrap();
    assert!(records.records.iter().any(|record| matches!(
        record,
        crate::recipient::history::HistoryRecord::Observed(observation)
            if matches!(observation.kind, HistoryObservationKind::PermanentAcquired { controller: PlayerId(2), .. })
    )));
}
