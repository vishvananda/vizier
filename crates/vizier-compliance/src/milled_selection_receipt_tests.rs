//! Exact printed mill, recipient proof, and the unrelated identical older card.

use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::state::{CardLikeRepresentation, ObjectRole};
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ViewerProjection,
};

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PRINTED: &str =
    include_str!("../../../compliance/cases/sets/IKO/gyruda-opponent-arrival.mtg");

fn live_mill_choice() -> MagicEngine {
    use vizier_content_magic::decode_scryfall_json_line;
    let oracle = include_str!("testdata/gyruda/official.jsonl")
        .lines()
        .map(|line| decode_scryfall_json_line(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Gyruda, Doom of Depths",
            "Grizzly Bears",
            "Centaur Courser",
            "Forest",
        ],
        &oracle,
    )
    .unwrap();
    let (initial, _) = PRINTED.split_once("  A cast").unwrap();
    let source = format!("{initial}  A cast $gyruda hold;\n}}\n");
    let input = parse_input(&source, "printed-mill").unwrap();
    let pack = compiler.compile_fixture(&input).unwrap();
    let input = elaborate_input(input, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let mut live = execute_fixture(fixture, &input).unwrap().fixture.engine;
    for command in 200..207 {
        let player = live.project(A).priority.holder.unwrap();
        let outcome = submit(&mut live, command, player, MagicCommand::PassPriority);
        if matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)) {
            break;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(
        live.pending_object_group_decision()
            .unwrap()
            .candidates
            .len(),
        1
    );
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(&live);
    vizier_magic_wire::decode_checkpoint_bytes(&bytes, live.card_pack().clone())
        .expect("native checkpoint rechecks the journal receipt")
}

fn submit(
    engine: &mut MagicEngine,
    command: u64,
    player: PlayerId,
    action: MagicCommand,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    engine.submit(meta, action)
}

fn choose(engine: &mut MagicEngine) {
    let choice = engine.pending_object_group_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let id = engine.pending_command_id().unwrap().0;
    let result = submit(
        engine,
        id,
        A,
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: choice.candidates,
        },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    let bear = engine.card_pack().id_for_name("Grizzly Bears").unwrap();
    let returns = engine.state().active_objects().filter(|(id, row)| {
        engine.object_owner(*id) == Some(B)
            && row.representation.card_like().and_then(CardLikeRepresentation::card_definition) == Some(bear)
            && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)
    }).count();
    assert_eq!(returns, 1);
}

#[test]
fn printed_committed_mill_requires_the_exact_receipt_and_does_not_mill_twice() {
    let mut native = live_mill_choice();
    let pack = native.card_pack().clone();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let view = crate::called_coin_receipt_tests::issued_view(&native, &mut projection);
    let admission = view.history_admission().unwrap();
    let receipt = admission
        .evidence()
        .milled_selection_receipt
        .as_ref()
        .unwrap();
    assert_eq!(receipt.arrivals.len(), 7);
    let graph = view.recipient().graph();
    let chosen = graph.pending_object_group.as_ref().unwrap().candidates[0];
    let bear = pack.id_for_name("Grizzly Bears").unwrap();
    let older = graph
        .zones
        .iter()
        .flat_map(|zone| &zone.cards)
        .find(|row| {
            row.handle != chosen
                && row.representation.card_definition() == Some(bear)
                && row.owner == B
        })
        .expect("unrelated prior copy")
        .handle;
    assert!(!receipt.arrivals.contains(&older));
    let mut hypothesis =
        crate::recipient_root_case_audit::known_hypothesis(&native, &view, &projection).unwrap();
    hypothesis.milled_selection_receipt = None;
    assert!(
        HypotheticalPosition::from_recipient_graph(pack.clone(), graph, &hypothesis, [8; 32])
            .is_err()
    );
    hypothesis.milled_selection_receipt = admission.milled_selection_receipt().cloned();
    let mut forged = graph.clone();
    forged.pending_object_group.as_mut().unwrap().candidates = vec![older];
    assert!(
        HypotheticalPosition::from_recipient_graph(pack.clone(), &forged, &hypothesis, [8; 32])
            .is_err()
    );
    let equivalent =
        HypotheticalPosition::from_recipient_graph(pack.clone(), graph, &hypothesis, [8; 32])
            .unwrap();
    assert_eq!(equivalent.recipient_graph(A).unwrap(), *graph);
    let mut root =
        MagicEngine::from_semantic_graph(native.match_id(), [8; 32], pack, graph, &hypothesis)
            .unwrap();
    let pending = native.pending_object_group_decision().unwrap();
    let older_native = native
        .state()
        .active_objects()
        .find(|(id, row)| {
            native.object_owner(*id) == Some(B)
                && row
                    .representation
                    .card_like()
                    .and_then(CardLikeRepresentation::card_definition)
                    == Some(bear)
                && !pending.candidates.contains(id)
        })
        .unwrap()
        .0;
    let pending_id = native.pending_command_id().unwrap().0;
    let wrong = submit(
        &mut native,
        pending_id,
        A,
        MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: vec![older_native],
        },
    );
    assert!(matches!(wrong, MagicOutcome::Rejected(_)), "{wrong:?}");
    assert_eq!(native.pending_object_group_decision().unwrap(), pending);
    let live_libraries = [native.hidden_zone_cards(A).0, native.hidden_zone_cards(B).0];
    choose(&mut root);
    choose(&mut native);
    for game in [&root, &native] {
        assert_eq!(
            [game.hidden_zone_cards(A).0, game.hidden_zone_cards(B).0],
            live_libraries
        );
    }
    assert!(native.pending_object_group_decision().is_none());
    assert!(root.pending_object_group_decision().is_none());
}

#[test]
fn printed_mill_packet_agrees_across_native_and_player_view() {
    use vizier_content_magic::decode_scryfall_json_line;
    let oracle = include_str!("testdata/gyruda/official.jsonl")
        .lines()
        .map(|line| decode_scryfall_json_line(line).unwrap())
        .collect::<Vec<_>>();
    let cases = [
        (
            "printed-gyruda-opponent-arrival",
            PRINTED,
            include_str!("../../../compliance/cases/sets/IKO/gyruda-opponent-arrival.check"),
        ),
        (
            "printed-gyruda-no-eligible-arrival",
            include_str!(
                "../../../compliance/cases/foundation/milled-selection/printed-gyruda-no-eligible-arrival.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/milled-selection/printed-gyruda-no-eligible-arrival.check"
            ),
        ),
        (
            "condition-1",
            include_str!("../../../compliance/cases/foundation/companion/condition-1.mtg"),
            include_str!("../../../compliance/cases/foundation/companion/condition-1.check"),
        ),
    ];
    let sources = cases.map(|(_, input, _)| input.as_bytes());
    let mut runner = crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle)
        .expect("build exact Oracle-ID fixture pack");
    for (name, input, expected) in cases {
        let native = runner(input.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = runner(input.as_bytes(), name, crate::ExecutionPath::PlayerView);
        let (status, facts) = expected.split_once('\n').unwrap();
        let expected_code = match status {
            "legal;" => 0,
            "illegal;" => 1,
            _ => unreachable!("invalid expected outcome {status:?}"),
        };
        assert_eq!(
            (native.code, recipient.code),
            (expected_code, expected_code),
            "{name}\nNative: {}\nPlayerView: {}",
            String::from_utf8_lossy(&native.output),
            String::from_utf8_lossy(&recipient.output),
        );
        if expected_code == 0 {
            assert_eq!(native.output, recipient.output);
            let observed = String::from_utf8_lossy(&native.output);
            for fact in facts.lines().map(str::trim).filter(|line| !line.is_empty()) {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(&observed, fact),
                    "{name} missing {fact}\n{observed}"
                );
            }
        }
    }
}
