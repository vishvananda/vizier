//! Party discounts reuse issued cast/payment actions and intrinsic paid-cost roots.
use crate::player_view_retained_cost_tests::{
    compare_cases,
    roots::{held_case, truth},
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

#[test]
fn party_foundations_and_exemplars_agree_through_player_views() {
    compare_cases(&[
        ("foundation/party/full-party", 0),
        ("foundation/party/overlap-assignment", 0),
        ("foundation/party/single-multitype", 1),
        ("foundation/party/duplicate-roles", 1),
        ("foundation/party/excluded-members", 1),
        ("foundation/party/empty-party", 0),
        ("foundation/party/scaled-discount", 0),
        ("foundation/party/colored-floor", 1),
        ("foundation/party/self-only", 1),
        ("foundation/party/current-members", 1),
    ]);
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "party-colored-floor-original",
            include_bytes!("testdata/party-colored-floor-original.mtg").as_slice(),
            include_str!("testdata/party-colored-floor-original.check"),
        ),
        (
            "party-scaled-discount-original",
            include_bytes!("testdata/party-scaled-discount-original.mtg").as_slice(),
            include_str!("testdata/party-scaled-discount-original.check"),
        ),
    ]);
    exemplars_agree_through_player_views();
}

#[test]
fn party_cost_rebuilds_for_both_recipients() {
    let held = held_case(include_str!(
        "../../../compliance/cases/foundation/party/full-party.mtg"
    ));
    let restored = MagicEngine::from_serialization_record(
        held.card_pack().clone(),
        held.serialization_record(),
    )
    .expect("checkpoint");
    assert_eq!(restored.serialization_record(), held.serialization_record());
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = held
            .semantic_reference_graph(viewer)
            .expect("party cost export");
        let paid = graph.stack[0]
            .references
            .paid_cost
            .as_ref()
            .expect("paid party spell");
        let locked = paid.locked.as_ref().expect("locked party cost");
        assert_eq!(locked.reductions.len(), 1);
        assert_eq!(locked.reductions[0].amount, 4.into());
        let decoded = decode_reference_graph(
            &encode_reference_graph(&graph).expect("encode"),
            held.card_pack(),
        )
        .expect("decode");
        assert_eq!(decoded, graph);
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([167; 16]),
            [167; 32],
            held.card_pack().clone(),
            &decoded,
            &truth(&held, &graph),
        )
        .expect("independent party root");
        assert_eq!(
            root.semantic_reference_graph(viewer)
                .expect("re-export")
                .stack,
            graph.stack
        );
        let mut native = held.clone();
        settle(&mut native);
        settle(&mut root);
        for recipient in [PlayerId(1), PlayerId(2)] {
            let native = native.semantic_reference_graph(recipient).unwrap();
            let root = root.semantic_reference_graph(recipient).unwrap();
            assert!(native.stack.is_empty() && root.stack.is_empty());
            assert_eq!(native.players, root.players);
            assert_eq!(native.battlefield.len(), root.battlefield.len());
        }
    }
}

fn settle(engine: &mut MagicEngine) {
    for next in 1_000..1_002 {
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority");
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(next),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn exemplars_agree_through_player_views() {
    macro_rules! case {
        ($slug:literal) => {
            (
                include_str!(concat!(
                    "../../../compliance/cases/sets/ZNR/",
                    $slug,
                    ".mtg"
                )),
                include_str!(concat!(
                    "../../../compliance/cases/sets/ZNR/",
                    $slug,
                    ".check"
                )),
            )
        };
    }
    let cases = [
        case!("sea-gate-colossus"),
        case!("shatterskull-minotaur"),
        case!("deadly-alliance"),
        case!("journey-to-oblivion"),
    ];
    let oracle = include_str!("../../../fixtures/cards/party-foundation-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<vizier_content_magic::CardSource>>();
    let sources = cases
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle).unwrap();
    for (source, check) in cases {
        let mut observations = Vec::new();
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), "party-exemplar", path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, 0, "{path:?}: {output}");
            for fact in check.lines().filter(|line| line.contains(" = ")) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
            observations.push(output);
        }
        assert_eq!(observations[0], observations[1]);
    }
}
