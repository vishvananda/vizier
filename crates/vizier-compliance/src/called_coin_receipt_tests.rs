//! Evidence for the explicit call and authenticated settlement across roots.

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::bot_search::BotMatchContext;
use vizier_magic::state::{CalledCoinFlipEvent, DecisionValue, MagicEventKind, ObjectRole};
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PlayerView, PlayerViewHistoryBoundary, PlayerViewHistoryEvidence, PlayerViewHistorySession,
    PlayerViewHistorySummary, RecipientHistoryPublisher, SemanticLocation, SemanticObjectReference,
    SemanticReferenceGraph, SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};

const SERIES: &str =
    include_str!("../../../compliance/cases/foundation/called-coin-series/wins-then-loss.mtg");
const A: PlayerId = PlayerId(1);

fn open_series() -> MagicEngine {
    use vizier_protocol::vizier::test::compliance::v1::action::Kind;
    let parsed = parse_input(SERIES, "Crazed Firecat").unwrap();
    let pack = CasePackCompiler::for_named_cards(&["Crazed Firecat"])
        .unwrap()
        .compile_fixture(&parsed)
        .unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let Some(Kind::Cast(cast)) = input.actions[0].kind.as_mut() else {
        panic!("printed first action casts Firecat");
    };
    cast.hold = true;
    let fixture = build_fixture(&input, pack).unwrap();
    let mut engine = execute_fixture(fixture, &input).unwrap().fixture.engine;
    for command in 331..336 {
        let player = engine.project(A).priority.holder.unwrap();
        let result = engine.submit(
            meta(&engine, player, ClientCommandId(command)),
            MagicCommand::PassPriority,
        );
        if matches!(result, MagicOutcome::SuspendedValueChoice(_)) {
            return engine;
        }
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
    panic!("Firecat did not ask for a call");
}

fn meta(engine: &MagicEngine, player: PlayerId, command_id: ClientCommandId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id,
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    }
}

fn call(engine: &mut MagicEngine, heads: bool) -> MagicOutcome {
    let decision = engine.pending_value_decision().unwrap();
    let meta = meta(
        engine,
        decision.player,
        engine.pending_command_id().unwrap(),
    );
    engine.submit(
        meta,
        MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            value: DecisionValue::Bool(heads),
        },
    )
}

fn settled(engine: &MagicEngine) -> Vec<CalledCoinFlipEvent> {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::CalledCoinFlip(flip) => Some(**flip),
            _ => None,
        })
        .collect()
}

pub(super) fn issued_view(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    let publisher = RecipientHistoryPublisher::from_native_checkpoint(engine, projection).unwrap();
    let fold = publisher.fold();
    let view = engine
        .player_view_with_history(
            projection,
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
            engine.card_pack(),
            BotMatchContext::for_recipient(engine, A, false).unwrap(),
        )
        .unwrap();
    let boundary = PlayerViewHistoryBoundary::from_view(&view, 1);
    let evidence = PlayerViewHistoryEvidence {
        bootstrap: Some(fold.checkpoint()),
        ..PlayerViewHistoryEvidence::default()
    };
    let issued = PlayerViewHistorySession::new(boundary.stream, 7)
        .unwrap()
        .admit(
            view,
            1,
            boundary,
            evidence,
            PlayerViewHistorySummary::Explicit,
        )
        .expect("admit the issued call receipt");
    let wire = vizier_magic_wire::encode_player_view(&issued).unwrap();
    let mut consumer = PlayerViewHistorySession::new(boundary.stream, 7).unwrap();
    vizier_magic_wire::decode_player_view_with_history(&wire, engine.card_pack(), 1, &mut consumer)
        .unwrap()
}

fn counters(engine: &MagicEngine) -> i64 {
    let id = engine.card_pack().id_for_name("Crazed Firecat").unwrap();
    engine
        .state()
        .active_objects()
        .map(|(_, object)| object)
        .filter(|object| {
            matches!(&object.role, ObjectRole::Permanent(_))
                && object
                    .representation
                    .card_like()
                    .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                    == Some(id)
        })
        .flat_map(|object| object.counters.values())
        .map(|count| count.get())
        .sum()
}

#[test]
fn each_explicit_call_is_settled_once_and_the_win_survives_both_roots() {
    let mut native = open_series();
    assert!(settled(&native).is_empty(), "RNG waits for the first call");
    let empty = issued_view(&native, &mut ViewerProjection::for_player_view(A, 7));
    let empty = empty
        .history_admission()
        .unwrap()
        .evidence()
        .called_coin_receipt
        .as_ref()
        .unwrap();
    assert_eq!((empty.wins, empty.last_call_heads), (0, None));
    assert_eq!(
        native.project(A).value_choice.unwrap().labels,
        ["Tails", "Heads"]
    );
    let first = native.pending_value_decision().unwrap();
    assert_eq!(
        first.candidates,
        [DecisionValue::Bool(false), DecisionValue::Bool(true)]
    );
    assert!(matches!(
        call(&mut native, true),
        MagicOutcome::SuspendedValueChoice(_)
    ));
    let flips = settled(&native);
    assert_eq!(flips.len(), 1);
    assert!(flips[0].won() && flips[0].heads());
    assert_eq!(flips[0].ordinal, 1);
    assert_eq!(counters(&native), 0);

    let pack = native.card_pack().clone();
    let bytes = vizier_magic_wire::encode_compacted_checkpoint_bytes(&native).unwrap();
    native = vizier_magic_wire::decode_checkpoint_bytes(&bytes, pack.clone()).unwrap();
    assert_eq!(settled(&native), flips);
    assert_ne!(native.pending_value_decision().unwrap().id, first.id);

    let mut projection = ViewerProjection::for_player_view(A, 7);
    let decoded = issued_view(&native, &mut projection);
    let graph = decoded.recipient().graph();
    let mut hypothesis = native
        .recipient_audit_successors(&projection, &decoded)
        .unwrap();
    hypothesis.rights = decoded.recipient().rights().clone();
    for player in &graph.players {
        hypothesis.hands.insert(player.id, Vec::new());
        hypothesis.libraries.insert(player.id, Vec::new());
    }
    let build = |graph: &SemanticReferenceGraph, hypothesis: &SemanticRootHypothesis| {
        HypotheticalPosition::from_recipient_graph(pack.clone(), graph, hypothesis, [1; 32])
    };
    assert!(
        build(graph, &hypothesis).is_err(),
        "omission loses the current win proof"
    );
    let admission = decoded.history_admission().unwrap();
    let mut missing = graph.clone();
    missing
        .pending_value_choice
        .as_mut()
        .unwrap()
        .called_coin_wins = Some(0);
    assert!(
        build(&missing, &hypothesis).is_err(),
        "a first call needs its issued empty prefix"
    );
    hypothesis.called_coin_receipt = admission.called_coin_receipt().cloned();
    let receipt = admission.evidence().called_coin_receipt.as_ref().unwrap();
    assert_eq!((receipt.wins, receipt.player), (1, A));

    let mut forged = graph.clone();
    forged
        .pending_value_choice
        .as_mut()
        .unwrap()
        .called_coin_wins = Some(2);
    assert!(
        build(&forged, &hypothesis).is_err(),
        "independent delivery binds the win count"
    );
    let definition = pack.id_for_name("Crazed Firecat").unwrap();
    let other = graph
        .battlefield
        .iter()
        .filter(|object| object.representation.card_definition() == Some(definition))
        .map(|object| SemanticObjectReference::Present(object.handle))
        .find(|object| *object != receipt.source)
        .expect("the other printed Firecat");
    let mut wrong_source = graph.clone();
    wrong_source
        .stack
        .iter_mut()
        .find(|entry| entry.object == receipt.stack_object)
        .unwrap()
        .references
        .source = Some(other);
    assert!(
        build(&wrong_source, &hypothesis).is_err(),
        "another legal Firecat cannot receive these wins"
    );
    let root = build(graph, &hypothesis).expect("verified repeated call");
    assert!(settled(root.engine()).is_empty());
    let replay = [true, false]
        .into_iter()
        .find_map(|heads| {
            let mut branch = root.engine().clone();
            matches!(call(&mut branch, heads), MagicOutcome::Committed(_)).then_some(branch)
        })
        .expect("one of the two calls loses on the next RNG outcome");
    let resumed = settled(&replay);
    assert_eq!(resumed.len(), 1);
    assert!(!resumed[0].won());
    assert_eq!(resumed[0].ordinal, 2);
    assert_eq!(counters(&replay), 1);

    assert!(matches!(
        call(&mut native, false),
        MagicOutcome::SuspendedValueChoice(_)
    ));
    let tails_view = issued_view(&native, &mut ViewerProjection::for_player_view(A, 7));
    let tails = tails_view
        .history_admission()
        .unwrap()
        .evidence()
        .called_coin_receipt
        .as_ref()
        .unwrap();
    assert_eq!((tails.wins, tails.last_landed_heads), (2, Some(false)));
    assert!(matches!(
        call(&mut native, true),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        settled(&native)
            .iter()
            .map(CalledCoinFlipEvent::won)
            .collect::<Vec<_>>(),
        [true, true, false]
    );
    assert_eq!(counters(&native), 2);
}
