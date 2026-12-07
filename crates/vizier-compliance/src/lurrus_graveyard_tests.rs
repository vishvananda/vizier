//! Printed Lurrus tests distinguish one source's used grant from the graveyard.

use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::{CardLikeRepresentation, ObjectRole};
use vizier_magic::{
    CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

use crate::{CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FIRST: &str =
    include_str!("../../../compliance/cases/foundation/02-casting/lurrus-one-grant.mtg");

fn oracle() -> Vec<vizier_content_magic::CardSource> {
    include_str!("testdata/lurrus-draft/official.jsonl")
        .lines()
        .map(|line| vizier_content_magic::decode_scryfall_json_line(line).unwrap())
        .collect()
}

fn spent_grant() -> MagicEngine {
    let first = FIRST.replace(
        "mana A = { colorless: 1, green: 1 }",
        "mana A = { colorless: 2, green: 2 }",
    );
    assert_ne!(first, FIRST);
    let input = parse_input(&first, "printed-lurrus-root").unwrap();
    let pack = CasePackCompiler::for_named_cards_with_sources(
        &["Lurrus of the Dream-Den", "Grizzly Bears"],
        &oracle(),
    )
    .unwrap()
    .compile_fixture(&input)
    .unwrap();
    let input = elaborate_input(input, &pack).unwrap();
    let start = build_fixture(&input, pack).unwrap();
    let live = execute_fixture(start, &input).unwrap().fixture.engine;
    let bytes = vizier_magic_wire::encode_checkpoint_bytes(&live);
    vizier_magic_wire::decode_checkpoint_bytes(&bytes, live.card_pack().clone()).unwrap()
}

fn second_bear_cast(game: &mut MagicEngine) -> MagicOutcome {
    let bear = game.card_pack().id_for_name("Grizzly Bears").unwrap();
    let mut matches = game.state().active_objects().filter(|(id, row)| {
        game.object_owner(*id) == Some(A)
            && matches!(&row.role, ObjectRole::ZoneCard)
            && row
                .representation
                .card_like()
                .and_then(CardLikeRepresentation::card_definition)
                == Some(bear)
    });
    let second = matches.next().unwrap().0;
    assert!(matches.next().is_none(), "the first bear already entered");
    drop(matches);
    let meta = MagicCommandMeta {
        match_id: game.match_id(),
        command_id: ClientCommandId(990),
        actor: ActorId(1),
        player: A,
        base_revision: game.state().revision(),
        origin: CommandOrigin::Player,
    };
    game.submit(meta, MagicCommand::CastSpell { object: second })
}

#[test]
fn a_completed_printed_grant_stays_spent_in_both_independent_recipient_roots() {
    let mut live = spent_grant();
    for player in [A, B] {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: live.match_id().0,
                recipient: player,
                rules: live.card_pack().ruleset().hash(),
                content: live.card_pack().canonical_hash(),
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = ViewerProjection::for_player_view(player, 7);
        let view = live
            .player_view(&mut projection, cursor, |player, kind| {
                Some(SemanticLocation {
                    region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .unwrap();
        let data = vizier_magic_wire::encode_player_view(&view).unwrap();
        let decoded = vizier_magic_wire::decode_player_view(&data, live.card_pack()).unwrap();
        let graph = decoded.recipient().graph();
        let hypothesis =
            crate::recipient_root_case_audit::known_hypothesis(&live, &decoded, &projection)
                .unwrap();
        let equivalent = HypotheticalPosition::from_recipient_graph(
            live.card_pack().clone(),
            graph,
            &hypothesis,
            [8; 32],
        )
        .unwrap();
        assert_eq!(equivalent.recipient_graph(player).unwrap(), *graph);
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([193; 16]),
            [193; 32],
            live.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .unwrap();
        assert!(matches!(
            second_bear_cast(&mut root),
            MagicOutcome::Rejected(_)
        ));
    }
    assert!(matches!(
        second_bear_cast(&mut live),
        MagicOutcome::Rejected(_)
    ));
}

#[test]
fn printed_lurrus_fixture_packet_agrees_across_execution_paths() {
    let cases = [
        (
            "condition-5",
            include_str!("../../../compliance/cases/foundation/companion/condition-5.mtg"),
            include_str!("../../../compliance/cases/foundation/companion/condition-5.check"),
        ),
        (
            "lurrus-one-grant",
            FIRST,
            include_str!("../../../compliance/cases/foundation/02-casting/lurrus-one-grant.check"),
        ),
        (
            "lurrus-used",
            include_str!("../../../compliance/cases/foundation/02-casting/lurrus-used.mtg"),
            include_str!("../../../compliance/cases/foundation/02-casting/lurrus-used.check"),
        ),
        (
            "lurrus-too-large",
            include_str!("../../../compliance/cases/foundation/02-casting/lurrus-too-large.mtg"),
            include_str!("../../../compliance/cases/foundation/02-casting/lurrus-too-large.check"),
        ),
        (
            "lurrus-nonpermanent",
            include_str!("../../../compliance/cases/sets/IKO/lurrus-nonpermanent-refused.mtg"),
            include_str!("../../../compliance/cases/sets/IKO/lurrus-nonpermanent-refused.check"),
        ),
        (
            "lurrus-new-incarnation",
            include_str!(
                "../../../compliance/cases/foundation/02-casting/lurrus-new-incarnation.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/02-casting/lurrus-new-incarnation.check"
            ),
        ),
    ];
    let sources = cases.map(|(_, source, _)| source.as_bytes());
    let official = oracle();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &official).unwrap();
    for (name, source, expected) in cases {
        let first = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let second = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        let (status, facts) = expected.split_once('\n').unwrap();
        let code = match status {
            "legal;" => 0,
            "illegal;" => 1,
            _ => panic!("{status}"),
        };
        assert_eq!(
            (first.code, second.code),
            (code, code),
            "{name}\nNative: {}\nPlayerView: {}",
            String::from_utf8_lossy(&first.output),
            String::from_utf8_lossy(&second.output)
        );
        if code == 0 {
            assert_eq!(first.output, second.output);
            let observed = String::from_utf8_lossy(&first.output);
            for fact in facts.lines().map(str::trim).filter(|line| !line.is_empty()) {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(&observed, fact),
                    "{name} missing {fact}\n{observed}"
                );
            }
        }
    }
}
