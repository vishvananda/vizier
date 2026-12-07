//! Captured mana remains bound to its spell when rebuilding either recipient root.
use crate::player_view_retained_cost_tests::roots::truth;
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn settle(engine: &mut MagicEngine) {
    for _ in 0..2 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let revision = engine.state().revision();
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(30_000 + revision.0),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn verify_roots(held: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = held
            .semantic_reference_graph(viewer)
            .expect("Increment export");
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), held.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([191; 16]),
            [191; 32],
            held.card_pack().clone(),
            &decoded,
            &truth(held, &graph),
        )
        .expect("independent Increment root");
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        if graph.stack.is_empty() {
            continue;
        }
        let mut native = held.clone();
        settle(&mut native);
        settle(&mut root);
        for recipient in [PlayerId(1), PlayerId(2)] {
            let expected = native.semantic_reference_graph(recipient).unwrap();
            let actual = root.semantic_reference_graph(recipient).unwrap();
            assert_eq!(actual.players, expected.players);
            assert_eq!(actual.battlefield, expected.battlefield);
            assert_eq!(actual.zones, expected.zones);
            assert_eq!(actual.stack, expected.stack);
        }
    }
}

#[test]
fn increment_payment_capture_roundtrips_and_rebuilds_for_both_recipients() {
    let cases = [
        (
            include_str!("../../../compliance/cases/foundation/increment/greater_power.mtg"),
            1,
        ),
        (
            include_str!("../../../compliance/cases/foundation/increment/equal_near_miss.mtg"),
            1,
        ),
        (
            include_str!("../../../compliance/cases/foundation/increment/intervening_growth.mtg"),
            2,
        ),
        (
            include_str!("../../../compliance/cases/foundation/increment/source_reentered.mtg"),
            5,
        ),
    ]
    .map(|(source, length)| {
        let source = source.replace("as $spell;", "as $spell hold;").replace(
            "as $pump targeting $subject;",
            "as $pump targeting $subject hold;",
        );
        (parse_input(&source, "increment-root.mtg").unwrap(), length)
    });
    let mut names = std::collections::BTreeSet::from(["Mountain".to_owned()]);
    for (input, _) in &cases {
        names.extend(crate::adapter::candidate_names(input));
    }
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    for (parsed, length) in cases {
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for count in [0, length] {
            let mut prefix = input.clone();
            prefix.actions.truncate(count);
            let executed =
                execute_fixture(build_fixture(&input, pack.clone()).unwrap(), &prefix).unwrap();
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "{:?}",
                executed.report
            );
            let mut held = executed.fixture.engine;
            verify_roots(&held);
            while !held
                .semantic_reference_graph(PlayerId(1))
                .unwrap()
                .stack
                .is_empty()
            {
                settle(&mut held);
                verify_roots(&held);
            }
        }
    }
}
