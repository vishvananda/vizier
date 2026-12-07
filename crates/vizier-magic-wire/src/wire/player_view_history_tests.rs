//! Wire admission ownership fixtures. Production event-time capture and full
//! bot rollout parity have separate traces and are not inferred from these.
use super::*;
use vizier_magic::recipient::ObservationHeader;
use vizier_magic::recipient::history::{
    HistoryBatch, HistoryRecord, HistoryStart, RulesHistoryFold,
};
use vizier_magic::state::{HistoryObservation, HistoryObservationKind};
use vizier_magic::{
    PlayerViewHistoryBatch, PlayerViewHistoryBoundary, PlayerViewHistoryEvidence as Evidence,
    PlayerViewHistorySession as Session, PlayerViewHistorySummary as Summary, RecipientCheckpoint,
    RecipientHistoryBindings, RecipientHistoryRebind,
};

fn initial(viewer: PlayerId) -> (CardPack, PlayerView, RulesHistoryFold, Session) {
    let (pack, engine) = game();
    let plain = view_for(&engine, viewer);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let mut source = RecipientHistoryBindings::new(&engine, &projection).unwrap();
    let baseline = source
        .baseline(&engine, &projection, HistoryStart::Game)
        .unwrap();
    let fold = RulesHistoryFold::from_baselines(
        *plain.recipient().knowledge().cursor(),
        7,
        baseline.players.clone(),
        vec![baseline],
    )
    .unwrap();
    let view = engine
        .player_view_with_history(
            &mut projection,
            *plain.recipient().knowledge().cursor(),
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
            &source,
            fold.position(),
        )
        .unwrap()
        .with_deck_context(
            &pack,
            BotMatchContext::for_recipient(&engine, viewer, false).unwrap(),
        )
        .unwrap();
    let session = Session::new(fold.cursor().record().scope, 7).unwrap();
    (pack, view, fold, session)
}

fn bootstrap(fold: &RulesHistoryFold) -> Evidence {
    Evidence {
        bootstrap: Some(fold.checkpoint()),
        ..Evidence::default()
    }
}

fn draw(fold: &RulesHistoryFold, count: usize) -> PlayerViewHistoryBatch {
    let baseline = &fold.checkpoint().flows[0].baseline;
    let batch = HistoryBatch {
        projection_epoch: 7,
        records: vec![HistoryRecord::Observed(HistoryObservation {
            flow: baseline.flow,
            turn: baseline.turn,
            kind: HistoryObservationKind::CardsDrawn {
                player: PlayerId(2),
                cards: vec![None; count],
            },
        })],
    };
    let cursor = fold.cursor().record();
    PlayerViewHistoryBatch {
        header: ObservationHeader::for_payload(cursor.scope, cursor.head, &batch).unwrap(),
        batch,
    }
}

fn applied(fold: &RulesHistoryFold, delta: &PlayerViewHistoryBatch) -> RulesHistoryFold {
    let mut result = fold.clone();
    result.apply_batch(delta.header, &delta.batch).unwrap();
    result
}

fn root(
    base: &PlayerView,
    pack: &CardPack,
    fold: &RulesHistoryFold,
    pending: bool,
    explicit: bool,
) -> PlayerView {
    let mut graph = base.recipient().graph().clone();
    graph.pending = pending;
    graph.rules_history.clear();
    let mut record = base.history_rebind().unwrap().record();
    record.position = fold.position();
    if explicit {
        graph.rules_history = RecipientHistoryRebind::restore(record.clone(), &graph)
            .unwrap()
            .from_fold(fold)
            .unwrap();
    }
    let recipient = RecipientCheckpoint::new(
        base.recipient().knowledge().clone(),
        graph,
        base.recipient().rights().clone(),
    )
    .unwrap();
    let mut client = base.view().clone();
    client.history.clear();
    let mut result = PlayerView::from_parts(
        pack,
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
    .with_history_rebind_record(record)
    .unwrap();
    if let Some(context) = base.deck_context() {
        result = result.with_deck_context(pack, context.clone()).unwrap();
    }
    if let Some(facts) = base.evaluation_permanents() {
        result = result.with_evaluation_permanents(facts.clone()).unwrap();
    }
    result
}

fn issue(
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

fn receiver(fold: &RulesHistoryFold) -> Session {
    Session::new(fold.cursor().record().scope, 7).unwrap()
}

fn metadata(message: &wire::PlayerView) -> wire::HistoryViewDelivery {
    wire::HistoryViewDelivery::decode(message.history.as_ref().unwrap().as_slice()).unwrap()
}

fn replace(message: &wire::PlayerView, value: &wire::HistoryViewDelivery) -> Vec<u8> {
    let mut message = message.clone();
    message.history = Some(value.encode_to_vec());
    message.encode_to_vec()
}

fn presentation() -> PlayerViewPresentation {
    PlayerViewPresentation {
        participants: [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|p| {
                (
                    p,
                    ViewParticipantPresentation {
                        display_name: format!("Player {}", p.0),
                        deck_back_id: "standard".into(),
                    },
                )
            })
            .collect(),
        art_publication_hash: None,
        cards: BTreeMap::new(),
    }
}

#[test]
fn presented_candidate_can_be_rejected_after_recovery_then_retried() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let delta = draw(&fold, 1);
    let advanced = applied(&fold, &delta);
    let issued = issue(
        &mut producer,
        root(&base, &pack, &advanced, false, false),
        8,
        Evidence {
            committed: vec![delta],
            ..bootstrap(&fold)
        },
        Summary::Recover,
    );
    let bytes = encode_presented_player_view(&issued, &presentation()).unwrap();
    let (input, _) = decode_presented_player_view_history_input(&bytes, &pack, 8).unwrap();
    let boundary = input.boundary();
    let mut consumer = Session::new(boundary.stream, boundary.projection_epoch).unwrap();
    let prepared = input.prepare(&mut consumer).unwrap();
    assert_eq!(
        prepared.view().recipient().graph(),
        issued.recipient().graph()
    );
    drop(prepared);
    assert!(consumer.committed().is_none());
    assert!(consumer.admitted().is_none());
    assert_eq!(consumer.last_delivery(), 0);
    let (input, _) = decode_presented_player_view_history_input(&bytes, &pack, 8).unwrap();
    assert_eq!(input.prepare(&mut consumer).unwrap().commit(), issued);
    assert_eq!(consumer.committed(), Some(&advanced));
    assert_eq!(consumer.last_delivery(), 8);
}

#[test]
fn explicit_history_round_trips_with_exact_native_admission_and_bytes() {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let (pack, base, fold, mut producer) = initial(viewer);
        let delta = draw(&fold, 1);
        let advanced = applied(&fold, &delta);
        let mut evidence = bootstrap(&fold);
        evidence.committed.push(delta);
        let issued = issue(
            &mut producer,
            root(&base, &pack, &advanced, false, true),
            8,
            evidence,
            Summary::Explicit,
        );
        let bytes = encode_player_view(&issued).unwrap();
        let mut consumer = receiver(&fold);
        let decoded = decode_player_view_with_history(&bytes, &pack, 8, &mut consumer).unwrap();
        assert_eq!(decoded, issued);
        assert_eq!(consumer.committed(), Some(&advanced));
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
        assert_eq!(
            decode_player_view(&bytes, &pack),
            Err(PlayerViewCodecError::MissingField("transport_delivery"))
        );
    }
}

#[test]
fn recovery_wire_omits_both_summaries_and_rebuilds_facts_for_both_recipients() {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let (pack, base, fold, mut producer) = initial(viewer);
        let delta = draw(&fold, 1);
        let advanced = applied(&fold, &delta);
        let mut evidence = bootstrap(&fold);
        evidence.committed.push(delta);
        let issued = issue(
            &mut producer,
            root(&base, &pack, &advanced, false, false),
            8,
            evidence,
            Summary::Recover,
        );
        assert_eq!(issued.recipient().graph().rules_history.len(), 1);
        let bytes = encode_player_view(&issued).unwrap();
        let message = wire::PlayerView::decode(bytes.as_slice()).unwrap();
        assert!(message.client.as_ref().unwrap().history.is_empty());
        let checkpoint = super::super::super::decode_recipient_checkpoint(
            &message.recipient.as_ref().unwrap().encode_to_vec(),
            &pack,
            &super::super::super::RecipientCapabilities::current(),
        )
        .unwrap();
        assert!(checkpoint.graph().rules_history.is_empty());
        let mut consumer = receiver(&fold);
        let decoded = decode_player_view_with_history(&bytes, &pack, 8, &mut consumer).unwrap();
        assert_eq!(decoded, issued);
        assert_eq!(
            decoded
                .history_admission()
                .unwrap()
                .recover(decoded.history_admission().unwrap().boundary())
                .unwrap(),
            issued.recipient().graph().rules_history
        );
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
        let mut contaminated = message;
        contaminated
            .client
            .as_mut()
            .unwrap()
            .history
            .push(mtg::VisibleHistoryFact::default());
        let mut isolated = receiver(&fold);
        assert!(decode_player_view_with_history(
            &contaminated.encode_to_vec(), &pack, 8, &mut isolated,
        ).is_err());
        assert!(isolated.committed().is_none());
    }
}

#[test]
fn wire_pending_replacement_abort_commit_and_duplicate_tails_are_isolated() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let prefix = draw(&fold, 1);
    let effective = applied(&fold, &prefix);
    let mut consumer = receiver(&fold);
    for delivery in [1, 2] {
        let mut evidence = if delivery == 1 {
            bootstrap(&fold)
        } else {
            Evidence::default()
        };
        evidence.pending = Some(prefix.clone());
        let view = issue(
            &mut producer,
            root(&base, &pack, &effective, true, true),
            delivery,
            evidence,
            Summary::Explicit,
        );
        decode_player_view_with_history(
            &encode_player_view(&view).unwrap(),
            &pack,
            delivery,
            &mut consumer,
        )
        .unwrap();
        assert_eq!(consumer.committed(), Some(&fold));
        assert_eq!(consumer.admitted().unwrap().effective(), &effective);
    }
    let aborted = issue(
        &mut producer,
        root(&base, &pack, &fold, false, true),
        3,
        Evidence::default(),
        Summary::Explicit,
    );
    decode_player_view_with_history(
        &encode_player_view(&aborted).unwrap(),
        &pack,
        3,
        &mut consumer,
    )
    .unwrap();
    assert_eq!(consumer.admitted().unwrap().effective(), &fold);
    for delivery in [4, 5] {
        let view = issue(
            &mut producer,
            root(&base, &pack, &effective, false, true),
            delivery,
            Evidence {
                committed: vec![prefix.clone()],
                ..Evidence::default()
            },
            Summary::Explicit,
        );
        decode_player_view_with_history(
            &encode_player_view(&view).unwrap(),
            &pack,
            delivery,
            &mut consumer,
        )
        .unwrap();
        assert_eq!(consumer.committed(), Some(&effective));
        assert_eq!(
            consumer.admitted().unwrap().effective().checkpoint().flows[0]
                .summary
                .facts
                .len(),
            1
        );
    }
}

#[test]
fn parsed_history_errors_revoke_admission_without_advancing_committed_state() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let issued = issue(&mut producer, base, 1, bootstrap(&fold), Summary::Explicit);
    let bytes = encode_player_view(&issued).unwrap();
    let message = wire::PlayerView::decode(bytes.as_slice()).unwrap();
    let mut consumer = receiver(&fold);
    decode_player_view_with_history(&bytes, &pack, 1, &mut consumer).unwrap();
    let mut invalid = Vec::new();
    let mut value = metadata(&message);
    value.boundary.as_mut().unwrap().delivery = 2;
    value.rebind.as_mut().unwrap().turns[0].graph = 999;
    invalid.push(replace(&message, &value));
    let mut value = metadata(&message);
    value.boundary.as_mut().unwrap().delivery = 2;
    value
        .bootstrap
        .as_mut()
        .unwrap()
        .extend_from_slice(&[0xa0, 0x06, 0x01]);
    invalid.push(replace(&message, &value));
    let mut value = metadata(&message);
    value.boundary.as_mut().unwrap().delivery = 2;
    value.rebind.as_mut().unwrap().flow = 999;
    invalid.push(replace(&message, &value));
    invalid.push(vec![0xff]);
    for bytes in invalid {
        assert!(decode_player_view_with_history(&bytes, &pack, 2, &mut consumer).is_err());
        assert!(consumer.admitted().is_none());
        assert_eq!(consumer.committed(), Some(&fold));
        assert_eq!(consumer.last_delivery(), 1);
    }
}

#[test]
fn root_and_history_versions_and_actual_delivery_cannot_be_inferred() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let issued = issue(&mut producer, base, 8, bootstrap(&fold), Summary::Explicit);
    let message =
        wire::PlayerView::decode(encode_player_view(&issued).unwrap().as_slice()).unwrap();
    let mut consumer = receiver(&fold);
    assert!(
        decode_player_view_with_history(&message.encode_to_vec(), &pack, 9, &mut consumer).is_err()
    );
    let mut old = message.clone();
    old.schema_version = 5;
    assert_eq!(
        decode_player_view_with_history(&old.encode_to_vec(), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::UnsupportedVersion)
    );
    let mut value = metadata(&message);
    value.schema_version += 1;
    assert_eq!(
        decode_player_view_with_history(&replace(&message, &value), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::UnsupportedVersion)
    );
    let mut absent = message;
    absent.history = None;
    assert_eq!(
        decode_player_view_with_history(&absent.encode_to_vec(), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::MissingField("history"))
    );
    assert!(consumer.committed().is_none());
}

#[test]
fn presented_history_admits_only_after_cosmetic_validation() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let issued = issue(&mut producer, base, 8, bootstrap(&fold), Summary::Explicit);
    let public = presentation();
    let bytes = encode_presented_player_view(&issued, &public).unwrap();
    let mut consumer = receiver(&fold);
    let (decoded, decoded_public) =
        decode_presented_player_view_with_history(&bytes, &pack, 8, &mut consumer).unwrap();
    assert_eq!(decoded, issued);
    assert_eq!(decoded_public, public);
    let mut malformed = wire::PlayerView::decode(bytes.as_slice()).unwrap();
    let mut value = metadata(&malformed);
    value.boundary.as_mut().unwrap().delivery = 9;
    malformed.history = Some(value.encode_to_vec());
    malformed.presentation.as_mut().unwrap().participants[0]
        .display_name
        .clear();
    assert!(
        decode_presented_player_view_with_history(
            &malformed.encode_to_vec(),
            &pack,
            9,
            &mut consumer
        )
        .is_err()
    );
    assert!(consumer.admitted().is_none());
    assert_eq!(consumer.committed(), Some(&fold));
    assert_eq!(consumer.last_delivery(), 8);
}

#[test]
fn component_unknown_fields_byte_bounds_and_aggregate_evidence_reject_atomically() {
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let issued = issue(&mut producer, base, 8, bootstrap(&fold), Summary::Explicit);
    let message =
        wire::PlayerView::decode(encode_player_view(&issued).unwrap().as_slice()).unwrap();
    let mut consumer = receiver(&fold);
    let mut unknown = message.clone();
    unknown
        .history
        .as_mut()
        .unwrap()
        .extend_from_slice(&[0xa0, 0x06, 0x01]);
    assert!(
        decode_player_view_with_history(&unknown.encode_to_vec(), &pack, 8, &mut consumer).is_err()
    );
    let mut oversized = message.clone();
    oversized.history = Some(vec![
        0;
        vizier_protocol::MAXIMUM_PLAYER_VIEW_HISTORY_BYTES + 1
    ]);
    assert_eq!(
        decode_player_view_with_history(&oversized.encode_to_vec(), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::TooLarge)
    );
    let delta = draw(&fold, 513);
    let bytes =
        super::super::super::encode_recipient_history_batch(&fold, delta.header, &delta.batch)
            .unwrap();
    let mut value = metadata(&message);
    value.committed = vec![bytes.clone(), bytes];
    assert_eq!(
        decode_player_view_with_history(&replace(&message, &value), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::History(
            vizier_magic::PlayerViewHistoryError::Bound
        ))
    );
    assert!(consumer.committed().is_none());
    assert!(consumer.admitted().is_none());
}

#[test]
fn recovered_facts_initialize_an_independent_root_and_survive_a_legal_step() {
    for viewer in [PlayerId(1), PlayerId(2)] {
        recovered_continuation(viewer);
    }
}

fn recovered_continuation(viewer: PlayerId) {
    let (pack, base, fold, mut producer) = initial(viewer);
    let delta = draw(&fold, 1);
    let advanced = applied(&fold, &delta);
    let mut evidence = bootstrap(&fold);
    evidence.committed.push(delta);
    let issued = issue(
        &mut producer,
        root(&base, &pack, &advanced, false, false),
        1,
        evidence,
        Summary::Recover,
    );
    let mut consumer = receiver(&fold);
    let decoded = decode_player_view_with_history(
        &encode_player_view(&issued).unwrap(),
        &pack,
        1,
        &mut consumer,
    )
    .unwrap();
    let definition = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    // Test-only composition hypotheses; no opponent list travels in the view.
    let decks = BTreeMap::from([
        (PlayerId(1), vec![definition; 3]),
        (PlayerId(2), vec![definition; 3]),
    ]);
    let checkpoint = decoded.recipient();
    let hypothesis = vizier_magic::sample_root_hypothesis(
        &pack,
        checkpoint.graph(),
        checkpoint.knowledge(),
        checkpoint.rights(),
        &decks,
        [19; 32],
    )
    .unwrap();
    let mut fresh = MagicEngine::from_semantic_graph(
        MatchId([19; 16]),
        [19; 32],
        pack,
        checkpoint.graph(),
        &hypothesis,
    )
    .unwrap();
    let is_draw = |fact: &vizier_magic::state::HistoryFact| {
        matches!(
            fact.kind,
            vizier_magic::state::HistoryFactKind::Drew {
                player: PlayerId(2),
                ordinal: 1,
                ..
            }
        )
    };
    assert!(
        fresh
            .state()
            .active_instance()
            .rules_history
            .facts
            .iter()
            .any(is_draw)
    );
    let actions = fresh.semantic_legal_actions(64).unwrap();
    let pass = actions
        .actions
        .iter()
        .find(|a| a.kind == SimulationActionKind::Pass)
        .unwrap();
    let (meta, command) = fresh
        .semantic_dispatch(pass, ActorId(u64::from(pass.player.0)), ClientCommandId(19))
        .unwrap();
    assert!(matches!(
        fresh.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(
        fresh
            .state()
            .active_instance()
            .rules_history
            .facts
            .iter()
            .any(is_draw)
    );
}

#[test]
fn wire_recovery_refuses_unknown_coverage_instead_of_inventing_zero_facts() {
    use vizier_magic::recipient::history::{HistoryCoverage, HistoryUnknown};
    let (pack, base, fold, mut producer) = initial(PlayerId(1));
    let issued = issue(&mut producer, base, 8, bootstrap(&fold), Summary::Explicit);
    let message =
        wire::PlayerView::decode(encode_player_view(&issued).unwrap().as_slice()).unwrap();
    let mut checkpoint = fold.checkpoint();
    checkpoint.flows[0].baseline.start = HistoryStart::Unknown(HistoryUnknown::AbsentBaseline);
    checkpoint.flows[0]
        .coverage
        .fill(HistoryCoverage::Unknown(HistoryUnknown::AbsentBaseline));
    let unknown = RulesHistoryFold::restore(checkpoint).unwrap();
    let mut value = metadata(&message);
    value.bootstrap =
        Some(super::super::super::encode_recipient_history_checkpoint(&unknown).unwrap());
    value.summary = wire::HistoryViewSummary::Recover as i32;
    let mut consumer = receiver(&fold);
    assert_eq!(
        decode_player_view_with_history(&replace(&message, &value), &pack, 8, &mut consumer),
        Err(PlayerViewCodecError::History(
            vizier_magic::PlayerViewHistoryError::Source(
                vizier_magic::HistorySourceError::Coverage
            )
        ))
    );
    assert!(consumer.committed().is_none());
    assert!(consumer.admitted().is_none());
}
