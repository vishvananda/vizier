//! Admission transaction tests. These isolate owner semantics from production
//! primitive capture; decoded rollouts and live delivery remain separate gates.
use super::*;
use crate::recipient::history::{
    HistoryBatch, HistoryRecord, HistoryReference, HistoryStart, HistoryTurnHandle,
    RulesHistoryFold,
};
use crate::recipient::{CursorRecord, ObservationHeader};
use crate::state::{
    GameInt, HistoryFactKind, HistoryObservation, HistoryObservationKind, HistoryRecipient,
};
use crate::{
    HistorySourceError, PlayerViewHistoryBatch, PlayerViewHistoryBoundary,
    PlayerViewHistoryError as Error, PlayerViewHistoryEvidence as Evidence,
    PlayerViewHistorySession as Session, PlayerViewHistorySummary as Summary,
    RecipientHistoryBindings, RecipientHistoryRebind,
};
use std::sync::Arc;

#[path = "player_view_history_transaction_tests.rs"]
mod transactions;

fn initial() -> (PlayerView, RulesHistoryFold, Session) {
    let engine = fixture();
    let viewer = PlayerId(1);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let baseline = bindings
        .baseline(&engine, &projection, HistoryStart::Game)
        .unwrap();
    let fold = RulesHistoryFold::from_baselines(
        cursor(&engine, viewer),
        7,
        baseline.players.clone(),
        vec![baseline],
    )
    .unwrap();
    let view = engine
        .player_view_with_history(
            &mut projection,
            cursor(&engine, viewer),
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
            &bindings,
            fold.position(),
        )
        .unwrap();
    let session = Session::new(fold.cursor().record().scope, 7).unwrap();
    (view, fold, session)
}

fn bootstrap(fold: &RulesHistoryFold) -> Evidence {
    Evidence {
        bootstrap: Some(fold.checkpoint()),
        ..Evidence::default()
    }
}

fn receipt(
    fold: &RulesHistoryFold,
    kinds: Vec<HistoryObservationKind<HistoryReference, HistoryTurnHandle>>,
) -> PlayerViewHistoryBatch {
    let baseline = &fold.checkpoint().flows[0].baseline;
    let batch = HistoryBatch {
        projection_epoch: 7,
        records: kinds
            .into_iter()
            .map(|kind| {
                HistoryRecord::Observed(HistoryObservation {
                    flow: baseline.flow,
                    turn: baseline.turn,
                    kind,
                })
            })
            .collect(),
    };
    let cursor = fold.cursor().record();
    PlayerViewHistoryBatch {
        header: ObservationHeader::for_payload(cursor.scope, cursor.head, &batch).unwrap(),
        batch,
    }
}

fn draw(fold: &RulesHistoryFold) -> PlayerViewHistoryBatch {
    receipt(
        fold,
        vec![HistoryObservationKind::CardsDrawn {
            player: PlayerId(2),
            cards: vec![None],
        }],
    )
}

fn applied(fold: &RulesHistoryFold, delta: &PlayerViewHistoryBatch) -> RulesHistoryFold {
    let mut result = fold.clone();
    result.apply_batch(delta.header, &delta.batch).unwrap();
    result
}

fn root(base: &PlayerView, fold: &RulesHistoryFold, pending: bool, explicit: bool) -> PlayerView {
    let mut graph = base.recipient().graph().clone();
    graph.pending = pending;
    graph.rules_history.clear();
    let mut bindings = base.history_rebind().unwrap().record();
    bindings.position = fold.position();
    let bridge = RecipientHistoryRebind::restore(bindings.clone(), &graph).unwrap();
    if explicit {
        graph.rules_history = bridge.from_fold(fold).unwrap();
    }
    let recipient = RecipientCheckpoint::new(
        base.recipient().knowledge().clone(),
        graph,
        base.recipient().rights().clone(),
    )
    .unwrap();
    // Neither presentation history nor graph facts supplies reconstruction.
    let mut client = base.view().clone();
    client.history.clear();
    PlayerView::from_parts(
        &fixture().card_pack().clone(),
        base.match_id(),
        7,
        client,
        recipient,
        (
            base.text_recipes().clone(),
            base.trigger_text_recipes().clone(),
        ),
        base.decision_parent(),
    )
    .unwrap()
    .with_history_rebind_record(bindings)
    .unwrap()
}

fn admit(
    session: &mut Session,
    view: PlayerView,
    delivery: u64,
    evidence: Evidence,
    summary: Summary,
) -> PlayerView {
    let boundary = PlayerViewHistoryBoundary::from_view(&view, delivery);
    session
        .admit(view, delivery, boundary, evidence, summary)
        .unwrap()
}

fn assert_rejected(
    session: &mut Session,
    view: PlayerView,
    delivery: u64,
    boundary: PlayerViewHistoryBoundary,
    evidence: Evidence,
    summary: Summary,
) -> Error {
    let committed = session.committed().cloned();
    let last = session.last_delivery();
    let error = session
        .admit(view, delivery, boundary, evidence, summary)
        .unwrap_err();
    assert_eq!(session.committed(), committed.as_ref());
    assert_eq!(session.last_delivery(), last);
    assert!(
        session.admitted().is_none(),
        "failure must revoke current view admission"
    );
    error
}

#[test]
fn pending_redelivery_abort_and_commit_do_not_contaminate_committed_history() {
    let (base, fold, mut session) = initial();
    let prefix = draw(&fold);
    let effective = applied(&fold, &prefix);
    let mut evidence = bootstrap(&fold);
    evidence.pending = Some(prefix.clone());
    let pending = root(&base, &effective, true, true);
    let first = admit(
        &mut session,
        pending.clone(),
        1,
        evidence.clone(),
        Summary::Explicit,
    );
    assert_eq!(session.committed(), Some(&fold));
    assert_eq!(first.history_admission().unwrap().effective(), &effective);
    let second = admit(
        &mut session,
        pending,
        2,
        Evidence {
            pending: Some(prefix.clone()),
            ..Evidence::default()
        },
        Summary::Explicit,
    );
    assert_eq!(session.committed(), Some(&fold));
    assert_eq!(second.history_admission().unwrap().effective(), &effective);
    assert_eq!(
        second
            .history_admission()
            .unwrap()
            .effective()
            .complete_summary_at(effective.position(), base.history_rebind().unwrap().flow())
            .unwrap()
            .facts
            .len(),
        1
    );
    assert!(
        session
            .admitted()
            .unwrap()
            .recover(first.history_admission().unwrap().boundary())
            .is_err()
    );
    // Abort: the replacement view has no prefix. Its committed base is intact.
    let aborted = admit(
        &mut session,
        base.clone(),
        3,
        Evidence::default(),
        Summary::Explicit,
    );
    assert_eq!(aborted.history_admission().unwrap().effective(), &fold);
    assert_eq!(session.committed(), Some(&fold));
    // The same primitive prefix becomes committed exactly once.
    let committed = root(&base, &effective, false, true);
    admit(
        &mut session,
        committed.clone(),
        4,
        Evidence {
            committed: vec![prefix.clone()],
            ..Evidence::default()
        },
        Summary::Explicit,
    );
    assert_eq!(session.committed(), Some(&effective));
    admit(
        &mut session,
        committed,
        5,
        Evidence {
            committed: vec![prefix],
            ..Evidence::default()
        },
        Summary::Explicit,
    );
    assert_eq!(session.committed(), Some(&effective));
}

#[test]
fn recovery_restores_omitted_graph_facts_from_primitive_evidence() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let expected = applied(&fold, &delta);
    let missing = root(&base, &expected, false, false);
    assert!(missing.recipient().graph().rules_history.is_empty());
    assert!(missing.view().history.is_empty());
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta);
    let recovered = admit(&mut session, missing, 7, evidence, Summary::Recover);
    let facts = &recovered.recipient().graph().rules_history;
    assert_eq!(facts.len(), 1);
    assert!(matches!(
        facts[0].kind,
        HistoryFactKind::Drew {
            player: PlayerId(2),
            card: None,
            ordinal: 1
        }
    ));
    let admitted = recovered.history_admission().unwrap();
    assert_eq!(admitted.recover(admitted.boundary()).unwrap(), *facts);
}

#[test]
fn issued_delivery_is_required_even_for_identical_roots() {
    let (view, fold, mut session) = initial();
    let first = admit(
        &mut session,
        view.clone(),
        9,
        bootstrap(&fold),
        Summary::Explicit,
    );
    let old = first.history_admission().unwrap().boundary();
    admit(
        &mut session,
        view.clone(),
        10,
        Evidence::default(),
        Summary::Explicit,
    );
    assert_eq!(session.admitted().unwrap().recover(old), Err(Error::Scope));
    assert_eq!(
        assert_rejected(
            &mut session,
            view.clone(),
            10,
            old,
            Evidence::default(),
            Summary::Explicit
        ),
        Error::Delivery
    );
    assert_eq!(session.committed(), Some(&fold));
    assert_eq!(session.last_delivery(), 10);
    admit(
        &mut session,
        view,
        11,
        Evidence::default(),
        Summary::Explicit,
    );
}

#[test]
fn admission_checks_each_public_boundary_field_and_revokes_on_failure() {
    let (view, fold, mut session) = initial();
    admit(
        &mut session,
        view.clone(),
        1,
        bootstrap(&fold),
        Summary::Explicit,
    );
    let correct = PlayerViewHistoryBoundary::from_view(&view, 2);
    let mut invalid = Vec::new();
    let mut value = correct;
    value.delivery = 3;
    invalid.push(value);
    let mut value = correct;
    value.projection_epoch = 8;
    invalid.push(value);
    let mut value = correct;
    value.stream.recipient = PlayerId(2);
    invalid.push(value);
    let mut value = correct;
    value.stream.session[0] ^= 1;
    invalid.push(value);
    let mut value = correct;
    value.stream.rules.0[0] ^= 1;
    invalid.push(value);
    let mut value = correct;
    value.stream.content.0[0] ^= 1;
    invalid.push(value);
    let mut value = correct;
    value.revision = StateRevision(value.revision.0 + 1);
    invalid.push(value);
    let mut value = correct;
    value.projected_event = vizier_core::EventSeq(value.projected_event.0 + 1);
    invalid.push(value);
    let mut value = correct;
    value.decision_parent = Some(ClientCommandId(42));
    invalid.push(value);
    let mut value = correct;
    value.decision = Some(PlayerViewDecisionScope {
        id: DecisionId(1),
        revision: value.revision,
        subject: PlayerId(1),
        authority: PlayerId(1),
    });
    invalid.push(value);
    for boundary in invalid {
        assert_eq!(
            assert_rejected(
                &mut session,
                view.clone(),
                2,
                boundary,
                Evidence::default(),
                Summary::Explicit
            ),
            Error::Scope
        );
    }
    admit(
        &mut session,
        view,
        2,
        Evidence::default(),
        Summary::Explicit,
    );
}

#[test]
fn pending_failure_leaves_a_staged_committed_tail_uninstalled() {
    let (base, fold, mut session) = initial();
    admit(
        &mut session,
        base.clone(),
        1,
        bootstrap(&fold),
        Summary::Explicit,
    );
    let first = draw(&fold);
    let advanced = applied(&fold, &first);
    let invalid = receipt(
        &advanced,
        vec![HistoryObservationKind::Damage {
            source: None,
            source_types: 0,
            recipient_types: 0,
            recipient: HistoryRecipient::Player(PlayerId(2)),
            amount: GameInt::ZERO,
        }],
    );
    let view = root(&base, &advanced, true, true);
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 2);
    let error = assert_rejected(
        &mut session,
        view,
        2,
        boundary,
        Evidence {
            bootstrap: None,
            committed: vec![first],
            pending: Some(invalid),
            object_coin_receipt: None,
            called_coin_receipt: None,
            library_mill_receipt: None,
            milled_selection_receipt: None,
        },
        Summary::Explicit,
    );
    assert!(matches!(error, Error::History(_)));
    assert_eq!(session.committed(), Some(&fold));
}

#[test]
fn explicit_summary_disagreement_and_recovery_unknowns_refuse_admission() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let expected = applied(&fold, &delta);
    let missing = root(&base, &expected, false, false);
    let boundary = PlayerViewHistoryBoundary::from_view(&missing, 1);
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta);
    assert!(matches!(
        assert_rejected(
            &mut session,
            missing,
            1,
            boundary,
            evidence,
            Summary::Explicit
        ),
        Error::History(_)
    ));
    let mut checkpoint = fold.checkpoint();
    checkpoint.flows[0].baseline.start = crate::recipient::history::HistoryStart::Unknown(
        crate::recipient::history::HistoryUnknown::AbsentBaseline,
    );
    checkpoint.flows[0]
        .coverage
        .fill(crate::recipient::history::HistoryCoverage::Unknown(
            crate::recipient::history::HistoryUnknown::AbsentBaseline,
        ));
    let boundary = PlayerViewHistoryBoundary::from_view(&base, 1);
    assert_eq!(
        assert_rejected(
            &mut session,
            base,
            1,
            boundary,
            Evidence {
                bootstrap: Some(checkpoint),
                ..Evidence::default()
            },
            Summary::Recover
        ),
        Error::Source(HistorySourceError::Coverage)
    );
}

#[test]
fn graph_head_and_current_turn_cannot_bind_a_different_fold() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let advanced = applied(&fold, &delta);
    let boundary = PlayerViewHistoryBoundary::from_view(&base, 1);
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta);
    assert_eq!(
        assert_rejected(
            &mut session,
            base.clone(),
            1,
            boundary,
            evidence,
            Summary::Explicit
        ),
        Error::Source(HistorySourceError::Position)
    );
    let mut checkpoint = fold.checkpoint();
    checkpoint.flows[0].baseline.turn = HistoryTurnHandle(9);
    assert_eq!(
        assert_rejected(
            &mut session,
            base,
            1,
            boundary,
            Evidence {
                bootstrap: Some(checkpoint),
                ..Evidence::default()
            },
            Summary::Explicit
        ),
        Error::Source(HistorySourceError::UnknownBinding)
    );
    assert!(session.committed().is_none());
    assert_ne!(advanced.position(), fold.position());
}

#[test]
fn committed_receipt_cannot_be_reused_as_a_pending_prefix() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let advanced = applied(&fold, &delta);
    let committed = root(&base, &advanced, false, true);
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta.clone());
    admit(&mut session, committed, 1, evidence, Summary::Explicit);
    let pending = root(&base, &advanced, true, true);
    let boundary = PlayerViewHistoryBoundary::from_view(&pending, 2);
    assert_eq!(
        assert_rejected(
            &mut session,
            pending,
            2,
            boundary,
            Evidence {
                pending: Some(delta),
                ..Evidence::default()
            },
            Summary::Explicit
        ),
        Error::Pending
    );
    assert_eq!(session.committed(), Some(&advanced));
}

#[test]
fn bootstrap_rollback_or_same_head_summary_fork_is_rejected() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let advanced = applied(&fold, &delta);
    let committed = root(&base, &advanced, false, true);
    admit(
        &mut session,
        committed.clone(),
        1,
        bootstrap(&advanced),
        Summary::Explicit,
    );
    let boundary = PlayerViewHistoryBoundary::from_view(&committed, 2);
    assert_eq!(
        assert_rejected(
            &mut session,
            committed.clone(),
            2,
            boundary,
            bootstrap(&fold),
            Summary::Explicit
        ),
        Error::CheckpointConflict
    );
    let mut fork = advanced.checkpoint();
    Arc::make_mut(&mut fork.flows[0].summary.facts).clear();
    assert_eq!(
        assert_rejected(
            &mut session,
            committed,
            2,
            boundary,
            Evidence {
                bootstrap: Some(fork),
                ..Evidence::default()
            },
            Summary::Explicit
        ),
        Error::CheckpointConflict
    );
}

#[test]
fn batch_and_aggregate_evidence_bounds_precede_staging() {
    let (base, fold, mut session) = initial();
    let boundary = PlayerViewHistoryBoundary::from_view(&base, 1);
    let empty = receipt(&fold, vec![]);
    let mut evidence = bootstrap(&fold);
    evidence.committed = vec![empty; crate::MAX_PLAYER_VIEW_HISTORY_BATCHES + 1];
    assert_eq!(
        assert_rejected(
            &mut session,
            base.clone(),
            1,
            boundary,
            evidence,
            Summary::Explicit
        ),
        Error::Bound
    );
    let repeated = receipt(
        &fold,
        vec![HistoryObservationKind::CardsDrawn {
            player: PlayerId(2),
            cards: vec![None; 513],
        }],
    );
    let mut evidence = bootstrap(&fold);
    evidence.committed = vec![repeated.clone()];
    evidence.pending = Some(repeated);
    assert_eq!(
        assert_rejected(&mut session, base, 1, boundary, evidence, Summary::Explicit),
        Error::Bound
    );
}

#[test]
fn reconnect_needs_a_baseline_and_revocation_retains_only_old_committed_state() {
    let (view, fold, mut session) = initial();
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 1);
    assert_eq!(
        assert_rejected(
            &mut session,
            view.clone(),
            1,
            boundary,
            Evidence::default(),
            Summary::Explicit
        ),
        Error::MissingBaseline
    );
    admit(
        &mut session,
        view.clone(),
        1,
        bootstrap(&fold),
        Summary::Explicit,
    );
    session.revoke();
    assert!(session.admitted().is_none());
    assert_eq!(session.committed(), Some(&fold));
    let mut reconnect = Session::new(fold.cursor().record().scope, 8).unwrap();
    assert_eq!(
        assert_rejected(
            &mut reconnect,
            view,
            1,
            boundary,
            bootstrap(&fold),
            Summary::Explicit
        ),
        Error::Scope
    );
}

#[test]
fn portable_rebind_rejects_unknown_zero_alias_and_foreign_anchors() {
    let (view, fold, _) = initial();
    let original = view.history_rebind().unwrap().record();
    let graph = view.recipient().graph();
    assert_eq!(
        RecipientHistoryRebind::restore(original.clone(), graph)
            .unwrap()
            .record(),
        original
    );
    let mut invalid = Vec::new();
    let mut value = original.clone();
    value
        .turns
        .insert(crate::SemanticTurn(999), HistoryTurnHandle(2));
    invalid.push(value);
    let mut value = original.clone();
    value
        .turns
        .insert(graph.history.current_turn, HistoryTurnHandle(0));
    invalid.push(value);
    let mut value = original.clone();
    value.snapshots.insert(
        crate::SemanticSnapshotHandle(999),
        crate::recipient::history::HistorySnapshotHandle(1),
    );
    invalid.push(value);
    let mut value = original.clone();
    value.flow.0 = 0;
    invalid.push(value);
    let mut value = original;
    value.position.cursor = ObservationCursor::restore(CursorRecord {
        scope: StreamScope {
            recipient: PlayerId(2),
            ..fold.cursor().record().scope
        },
        ..fold.cursor().record()
    })
    .unwrap();
    invalid.push(value);
    for value in invalid {
        assert!(RecipientHistoryRebind::restore(value, graph).is_err());
    }
}

#[test]
fn portable_turn_bindings_preserve_chronology_and_reject_aliases() {
    let (view, _, _) = initial();
    let mut graph = view.recipient().graph().clone();
    let older = crate::SemanticTurn(2);
    graph.history.turns.insert(0, older);
    let original = view.history_rebind().unwrap().record();
    let mut alias = original.clone();
    alias.turns.insert(older, HistoryTurnHandle(1));
    assert!(RecipientHistoryRebind::restore(alias, &graph).is_err());
    let mut reversed = original.clone();
    reversed.turns.insert(older, HistoryTurnHandle(2));
    assert!(RecipientHistoryRebind::restore(reversed, &graph).is_err());
    let mut chronological = original;
    chronological.turns.insert(older, HistoryTurnHandle(1));
    chronological
        .turns
        .insert(graph.history.current_turn, HistoryTurnHandle(2));
    assert!(RecipientHistoryRebind::restore(chronological, &graph).is_ok());
}

#[test]
fn recovery_cannot_merge_with_an_explicit_summary() {
    let (base, fold, mut session) = initial();
    let delta = draw(&fold);
    let advanced = applied(&fold, &delta);
    let view = root(&base, &advanced, false, true);
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 1);
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta);
    assert_eq!(
        assert_rejected(&mut session, view, 1, boundary, evidence, Summary::Recover),
        Error::SummaryPresent
    );
}
