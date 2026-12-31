//! Native same-export history bindings. Decoded stream/wire admission is a
//! later gate; these checks must not be treated as complete rollout parity.
use super::*;
use crate::recipient::history::{
    HistoryCapabilities, HistoryPosition, HistoryStart, HistoryUnknown, RulesHistoryFold,
    StreamRulesHistory,
};
use crate::state::{HistoryFact, HistoryFactKind, HistorySpan, TurnId};
use crate::{HistorySourceError, RecipientHistoryBindings};

#[test]
fn history_export_rejects_foreign_and_rotated_scopes_atomically() {
    let engine = fixture();
    let projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    bindings
        .baseline(
            &engine,
            &projection,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        )
        .unwrap();
    for (viewer, epoch, error) in [
        (PlayerId(2), 7, HistorySourceError::Scope),
        (PlayerId(1), 8, HistorySourceError::Epoch),
    ] {
        let mut projection = ViewerProjection::for_player_view(viewer, epoch);
        let before = projection.clone();
        let result = engine.player_view_with_history(
            &mut projection,
            cursor(&engine, viewer),
            |_, _| None,
            &bindings,
            HistoryPosition {
                cursor: cursor(&engine, viewer),
                projection_epoch: epoch,
            },
        );
        assert_eq!(result, Err(PlayerViewError::History(error)));
        assert_eq!(projection, before);
    }
}

#[test]
fn history_export_rejects_identity_rotation_discovered_during_projection() {
    let mut engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let _ = engine.project_with(&mut projection);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    bindings
        .baseline(
            &engine,
            &projection,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        )
        .unwrap();
    let game = engine.state.active_game_id();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(2))).region;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .regions
        .get_mut(library)
        .unwrap()
        .identity_epoch += 1;
    let before = projection.clone();
    let source_before = bindings.clone();
    // The public projection epoch has not rotated yet; project_with discovers
    // the hidden-region boundary. Refuse its old history linkage after discovery.
    assert_eq!(projection.epoch(), 7);
    let result = engine.player_view_with_history(
        &mut projection,
        cursor(&engine, PlayerId(1)),
        |_, _| None,
        &bindings,
        HistoryPosition {
            cursor: cursor(&engine, PlayerId(1)),
            projection_epoch: 7,
        },
    );
    assert_eq!(
        result,
        Err(PlayerViewError::History(HistorySourceError::Epoch))
    );
    assert_eq!(projection, before);
    assert_eq!(bindings, source_before);
}

#[test]
fn missing_primitive_turn_cannot_be_allocated_from_an_explicit_summary() {
    let mut engine = fixture();
    let address = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn
        .turn = TurnId(42);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    bindings
        .baseline(
            &engine,
            &projection,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        )
        .unwrap();
    engine
        .state
        .instances
        .get_mut(address.game)
        .unwrap()
        .rules_history
        .record(HistoryFact {
            flow: address.flow,
            turn: TurnId(41),
            span: HistorySpan::Game,
            kind: HistoryFactKind::TurnEnded {
                player: PlayerId(1),
            },
        });
    let before = projection.clone();
    let source_before = bindings.clone();
    let result = engine.player_view_with_history(
        &mut projection,
        cursor(&engine, PlayerId(1)),
        |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        },
        &bindings,
        HistoryPosition {
            cursor: cursor(&engine, PlayerId(1)),
            projection_epoch: 7,
        },
    );
    assert_eq!(
        result,
        Err(PlayerViewError::Graph(SimulationError::IncompleteKnowledge))
    );
    assert_eq!(projection, before);
    assert_eq!(bindings, source_before);
    assert_eq!(bindings.turn(engine.active_flow_id(), TurnId(41)), None);
}

#[test]
fn rebind_rejects_foreign_flow_and_unknown_turn_without_inventing_facts() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let baseline = bindings
        .baseline(
            &engine,
            &projection,
            HistoryStart::Unknown(HistoryUnknown::AbsentBaseline),
        )
        .unwrap();
    let view = engine
        .player_view_with_history(
            &mut projection,
            cursor(&engine, PlayerId(1)),
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
            &bindings,
            HistoryPosition {
                cursor: cursor(&engine, PlayerId(1)),
                projection_epoch: 7,
            },
        )
        .unwrap();
    let bridge = view.history_rebind().unwrap();
    let position = HistoryPosition {
        cursor: cursor(&engine, PlayerId(1)),
        projection_epoch: 7,
    };
    let empty = StreamRulesHistory::default();
    assert_eq!(
        bridge.from_stream(
            HistoryPosition {
                projection_epoch: 8,
                ..position
            },
            &empty
        ),
        Err(HistorySourceError::Epoch)
    );
    assert_eq!(
        bridge.from_stream(
            HistoryPosition {
                cursor: cursor(&engine, PlayerId(2)),
                ..position
            },
            &empty
        ),
        Err(HistorySourceError::Scope)
    );
    let mut summary = StreamRulesHistory::default();
    summary.record(HistoryFact {
        flow: crate::recipient::history::HistoryFlowHandle(999),
        turn: baseline.turn,
        span: HistorySpan::Game,
        kind: HistoryFactKind::TurnEnded {
            player: PlayerId(1),
        },
    });
    assert_eq!(
        bridge.from_stream(position, &summary),
        Err(HistorySourceError::UnsupportedFlow)
    );
    summary.facts = crate::state::HistoryFacts::from(vec![HistoryFact {
        flow: baseline.flow,
        turn: crate::recipient::history::HistoryTurnHandle(999),
        span: HistorySpan::Game,
        kind: HistoryFactKind::TurnEnded {
            player: PlayerId(1),
        },
    }]);
    assert_eq!(
        bridge.from_stream(position, &summary),
        Err(HistorySourceError::UnknownBinding)
    );
}

fn bound_fold(start: HistoryStart) -> (PlayerView, RulesHistoryFold) {
    let engine = fixture();
    let viewer = PlayerId(1);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let baseline = bindings.baseline(&engine, &projection, start).unwrap();
    let knowledge = cursor(&engine, viewer);
    let history = ObservationCursor::new(
        knowledge.record().scope,
        Position {
            sequence: 17,
            digest: Hash256([18; 32]),
        },
    )
    .unwrap();
    let fold =
        RulesHistoryFold::from_baselines(history, 7, baseline.players.clone(), vec![baseline])
            .unwrap();
    let view = engine
        .player_view_with_history(
            &mut projection,
            knowledge,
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
    (view, fold)
}

#[test]
fn history_recovery_checks_an_independent_exact_head_before_coverage() {
    // Baseline truth remains the trusted source's claim. This test checks head
    // admission, not parity with a reconstructed production trace.
    let (view, fold) = bound_fold(HistoryStart::Game);
    let bridge = view.history_rebind().unwrap();
    let accepted = bridge.position();
    assert_ne!(
        accepted.cursor.record().head,
        view.recipient().knowledge().cursor().record().head
    );
    assert_eq!(bridge.from_fold(&fold), Ok(Vec::new()));
    for head in [
        Position {
            sequence: 16,
            ..accepted.cursor.record().head
        },
        Position {
            sequence: 18,
            ..accepted.cursor.record().head
        },
        Position {
            digest: Hash256([19; 32]),
            ..accepted.cursor.record().head
        },
    ] {
        let mut checkpoint = fold.checkpoint();
        checkpoint.cursor = ObservationCursor::new(accepted.cursor.record().scope, head).unwrap();
        let stale = RulesHistoryFold::restore(checkpoint).unwrap();
        assert_eq!(bridge.from_fold(&stale), Err(HistorySourceError::Position));
        assert_eq!(
            bridge.from_stream(stale.position(), &StreamRulesHistory::default()),
            Err(HistorySourceError::Position)
        );
    }
}

#[test]
fn empty_unknown_folds_cannot_be_recovered_as_known_zero() {
    for reason in [
        HistoryUnknown::AbsentBaseline,
        HistoryUnknown::MissingSegment,
    ] {
        let (view, fold) = bound_fold(HistoryStart::Unknown(reason));
        assert_eq!(
            view.history_rebind().unwrap().from_fold(&fold),
            Err(HistorySourceError::Coverage)
        );
    }
    let (view, fold) = bound_fold(HistoryStart::Game);
    let mut checkpoint = fold.checkpoint();
    checkpoint.flows[0].baseline.capabilities = HistoryCapabilities::NONE;
    checkpoint.flows[0].coverage =
        [crate::recipient::history::HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence);
            crate::state::RULES_HISTORY_FAMILY_COUNT];
    let unsupported = RulesHistoryFold::restore(checkpoint).unwrap();
    assert_eq!(
        view.history_rebind().unwrap().from_fold(&unsupported),
        Err(HistorySourceError::Coverage)
    );
}

#[test]
fn wrong_history_head_scope_or_epoch_rejects_without_projection_changes() {
    let engine = fixture();
    let viewer = PlayerId(1);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let before = projection.clone();
    for (recipient, projection_epoch, error) in [
        (PlayerId(2), 7, HistorySourceError::Scope),
        (viewer, 8, HistorySourceError::Epoch),
    ] {
        let result = engine.player_view_with_history(
            &mut projection,
            cursor(&engine, viewer),
            |_, _| None,
            &bindings,
            HistoryPosition {
                cursor: cursor(&engine, recipient),
                projection_epoch,
            },
        );
        assert_eq!(result, Err(PlayerViewError::History(error)));
        assert_eq!(projection, before);
    }
}
