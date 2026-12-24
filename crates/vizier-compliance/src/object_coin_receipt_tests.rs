//! Settled random receipts and authenticated roots for the printed coin cases.

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::bot_search::BotMatchContext;
use vizier_magic::state::{CardLikeRepresentation, MagicEventKind, ZoneKind};
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PlayerViewHistoryBoundary, PlayerViewHistoryEvidence, PlayerViewHistorySession,
    PlayerViewHistorySummary, RecipientHistoryPublisher, ReplacementChoiceKind, SemanticLocation,
    SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};

const CHOICE: &str = include_str!(
    "../../../compliance/cases/foundation/uncalled-object-coins/destruction-choice.mtg"
);
const ELIGIBLE: &str = include_str!(
    "../../../compliance/cases/foundation/uncalled-object-coins/eligible-incarnations.mtg"
);
const A: PlayerId = PlayerId(1);

fn parsed(
    source: &str,
) -> (
    crate::BuiltFixture,
    vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Rakdos, the Showstopper",
        "Horned Troll",
        "Hyena Umbra",
        "Foul Imp",
        "Vexing Devil",
        "Grizzly Bears",
        "Savannah Lions",
    ])
    .expect("printed card sources");
    let parsed = parse_input(source, "object coins").expect("printed scenario");
    let pack = compiler.compile_fixture(&parsed).expect("printed pack");
    let input = elaborate_input(parsed, &pack).expect("typed scenario");
    (build_fixture(&input, pack).expect("stage scenario"), input)
}

fn coins(engine: &MagicEngine) -> Vec<vizier_magic::state::ObjectCoinFlipEvent> {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ObjectCoinFlip(flip) => Some(**flip),
            _ => None,
        })
        .collect()
}

#[test]
fn printed_series_samples_exact_incarnations_across_slices() {
    let (fixture, input) = parsed(ELIGIBLE);
    let original = fixture.objects.clone();
    let slice = settle_through_slices(fixture.clone(), input.clone());
    let direct = execute_fixture(fixture, &input)
        .expect("resolve printed Rakdos trigger")
        .fixture
        .engine;
    let sampled = coins(&slice);
    assert_eq!(sampled, coins(&direct));
    assert_eq!(sampled.len(), 2);
    assert_eq!(sampled[0].ordinal, 0);
    assert_eq!(sampled[1].ordinal, 1);
    assert_ne!(sampled[0].heads(), sampled[1].heads());
    for alias in ["bear", "lion"] {
        // The original card incarnation remains the one the coin names even
        // when the destruction creates a successor in its owner's graveyard.
        let id = original[alias];
        assert!(
            sampled
                .iter()
                .any(|flip| flip.player == A && flip.object == id)
        );
    }
    // The prefix above advances priority with explicit command IDs; the
    // random entries, outcomes and terminal physical placements must agree.
    let active = |engine: &MagicEngine| {
        engine
            .state()
            .active_objects()
            .map(|(id, object)| (id, object.location))
            .collect::<Vec<_>>()
    };
    assert_eq!(active(&slice), active(&direct));
}

fn settle_through_slices(
    fixture: crate::BuiltFixture,
    input: vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) -> MagicEngine {
    let mut engine = hold_rakdos(fixture, input, 1);
    engine
        .set_work_budget(coin_slice_budget(engine.card_pack()))
        .unwrap();
    let mut restored_progress = false;
    for command in 501..506 {
        let meta = pass_meta(&engine, command);
        let mut result = engine.submit_tracked(meta, MagicCommand::PassPriority);
        while matches!(result.outcome, MagicOutcome::WorkYield(_)) {
            let record = engine.serialization_record();
            let pending = record
                .boundary_work
                .as_ref()
                .and_then(|work| work.evaluation.as_ref())
                .and_then(|work| work.evaluation.requests.front());
            if !restored_progress
                && matches!(pending, Some(vizier_magic::state::EvaluationRequest::ObjectCoinFlips(work))
                    if work.next > 0 && !work.complete())
            {
                let bytes = vizier_magic_wire::encode_checkpoint_bytes(&engine);
                engine =
                    vizier_magic_wire::decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
                        .expect("restore committed slice prefix");
                restored_progress = true;
            }
            result = engine.resume_work_tracked().expect("pending slice");
        }
        assert!(
            matches!(result.outcome, MagicOutcome::Committed(_)),
            "{:?}",
            result.outcome
        );
        if !coins(&engine).is_empty() {
            assert!(restored_progress, "checkpoint after the first flip");
            return engine;
        }
    }
    panic!("Rakdos resolution did not finish");
}

fn hold_rakdos(
    fixture: crate::BuiltFixture,
    mut input: vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
    count: usize,
) -> MagicEngine {
    use vizier_protocol::vizier::test::compliance::v1::action::Kind;
    input.actions.truncate(count);
    let Some(Kind::Cast(cast)) = input.actions.last_mut().unwrap().kind.as_mut() else {
        panic!("printed Rakdos cast");
    };
    cast.hold = true;
    execute_fixture(fixture, &input)
        .expect("start Rakdos spell")
        .fixture
        .engine
}

fn pass_meta(engine: &MagicEngine, command: u64) -> MagicCommandMeta {
    let player = engine.project(A).priority.holder.expect("ordinary pass");
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    }
}

fn coin_slice_budget(pack: &vizier_magic::CardPack) -> u32 {
    let source = pack.id_for_name("Rakdos, the Showstopper").unwrap();
    let program = pack
        .abilities(source)
        .iter()
        .filter_map(|ability| ability.primary_program())
        .find_map(|id| pack.catalog().program(id))
        .expect("compiled coin program");
    let report = pack
        .ruleset()
        .verify(program)
        .expect("verified coin program");
    // The last verified unit is Return. Leave it available for the first
    // native flip, then restore before the second flip advances RNG.
    u32::try_from(report.worst_case_work).expect("one flip after the verified prefix")
}

#[test]
fn issued_settled_prefix_is_required_for_independent_replacement_root() {
    let (fixture, input) = parsed(CHOICE);
    let mut engine = hold_rakdos(fixture, input, 3);
    for command in 601..606 {
        let outcome = engine.submit(pass_meta(&engine, command), MagicCommand::PassPriority);
        if matches!(outcome, MagicOutcome::SuspendedReplacement(_)) {
            break;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert!(engine.pending_replacement_decision().is_some());
    let pack = engine.card_pack();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let publisher =
        RecipientHistoryPublisher::from_native_checkpoint(&engine, &mut projection).unwrap();
    let fold = publisher.fold();
    let view = engine
        .player_view_with_history(
            &mut projection,
            fold.cursor(),
            |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
            publisher.bindings(),
            fold.position(),
        )
        .unwrap()
        .with_deck_context(
            pack,
            BotMatchContext::for_recipient(&engine, A, false).unwrap(),
        )
        .unwrap();
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 1);
    let mut producer = PlayerViewHistorySession::new(boundary.stream, 7).unwrap();
    let evidence = PlayerViewHistoryEvidence {
        bootstrap: Some(fold.checkpoint()),
        ..PlayerViewHistoryEvidence::default()
    };
    let issued = producer
        .admit(
            view,
            1,
            boundary,
            evidence,
            PlayerViewHistorySummary::Explicit,
        )
        .expect("admit the issued settled receipt");
    let receipt = issued
        .history_admission()
        .unwrap()
        .evidence()
        .object_coin_receipt
        .as_ref()
        .unwrap();
    assert_eq!(receipt.flips.len(), 1);
    assert!(!receipt.flips[0].heads);
    let bytes = vizier_magic_wire::encode_player_view(&issued).unwrap();
    let mut consumer = PlayerViewHistorySession::new(boundary.stream, 7).unwrap();
    let decoded =
        vizier_magic_wire::decode_player_view_with_history(&bytes, pack, 1, &mut consumer).unwrap();
    let graph = decoded.recipient().graph();
    let mut hypothesis: SemanticRootHypothesis = engine
        .recipient_audit_successors(&projection, &decoded)
        .expect("public fixture successor witness");
    hypothesis.rights = decoded.recipient().rights().clone();
    for player in &graph.players {
        hypothesis.hands.insert(player.id, Vec::new());
        hypothesis.libraries.insert(player.id, Vec::new());
    }
    let build = |graph: &vizier_magic::SemanticReferenceGraph,
                 hypothesis: &SemanticRootHypothesis| {
        HypotheticalPosition::from_recipient_graph(pack.clone(), graph, hypothesis, [1; 32])
    };
    assert!(build(graph, &hypothesis).is_err());
    hypothesis.object_coin_receipt = decoded
        .history_admission()
        .unwrap()
        .object_coin_receipt()
        .cloned();
    let rebuilt = build(graph, &hypothesis).expect("independent settled-coin root");
    let mut forged = graph.clone();
    forged
        .pending_destruction_protection
        .as_mut()
        .unwrap()
        .coin_flip_count = Some(2);
    assert!(build(&forged, &hypothesis).is_err());
    let mut replay = rebuilt.engine().clone();
    choose_umbra(&mut replay);
    assert!(
        coins(&replay).is_empty(),
        "the replacement must not sample again"
    );
    let aura = replay.card_pack().id_for_name("Hyena Umbra").unwrap();
    let flow = replay.state().active_flow_context().unwrap();
    let location = flow.location(ZoneKind::Graveyard, Some(A)).unwrap();
    assert!(
        flow.objects_in(location).unwrap().iter().any(|&object| {
            replay
                .state()
                .active_object(object)
                .and_then(|row| row.representation.card_like())
                .and_then(CardLikeRepresentation::card_definition)
                == Some(aura)
        }),
        "the established replacement answer applies normally",
    );
}

fn choose_umbra(engine: &mut MagicEngine) {
    let pending = engine.pending_replacement_decision().unwrap();
    let option = pending
        .options
        .iter()
        .find(|value| value.kind == ReplacementChoiceKind::UmbraArmor)
        .unwrap();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine.pending_command_id().unwrap_or(ClientCommandId(8)),
        actor: ActorId(u64::from(pending.authority.0)),
        player: pending.player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(
        meta,
        MagicCommand::ChooseReplacement {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            option: option.id,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
