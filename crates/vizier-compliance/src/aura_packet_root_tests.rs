#[path = "aura_counter_packet_review.rs"]
mod counter_packet;
use crate::player_view_retained_cost_tests::roots::truth;
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

pub(crate) fn fixture(source: &str, actions: &str) -> MagicEngine {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Volcanic Upheaval",
        "Genju of the Fields",
        "Psychic Possession",
        "Reach Through Mists",
        "Kaya's Ghostform",
        "Bilbo's Deadly Slice",
        "Tarmogoyf Nest",
        "Fruit of Tizerus",
        "Memnite",
        "Dwarven Trader",
        "Shock",
    ])
    .unwrap();
    let source = format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    );
    let parsed = parse_input(&source, "generic Aura root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}: {source}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

pub(crate) fn settle(engine: &mut MagicEngine, accept: bool) {
    let mut next = 1_000;
    for _ in 0..20 {
        if engine.project(PlayerId(1)).stack.is_empty()
            && engine.pending_object_choice_decision().is_none()
        {
            return;
        }
        let (player, command) = if let Some(choice) = engine.pending_object_choice_decision() {
            (
                choice.player,
                if accept && !choice.candidates.is_empty() {
                    choice.choose(choice.candidates[0]).unwrap()
                } else {
                    choice.cancel()
                },
            )
        } else {
            (
                engine
                    .project(PlayerId(1))
                    .priority
                    .holder
                    .expect("priority"),
                MagicCommand::PassPriority,
            )
        };
        let command_id = engine.pending_command_id().unwrap_or(ClientCommandId(next));
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id,
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            command,
        );
        match outcome {
            MagicOutcome::Committed(_) | MagicOutcome::DecisionAborted => next += 1,
            MagicOutcome::SuspendedObjectChoice(_) => {}
            other => panic!("settlement: {other:?}"),
        }
    }
    panic!("bounded settlement");
}

pub(crate) fn copy_count_named_token_and_source_return_rebuild_for_each_recipient() {
    counter_packet::assert_contract();
    let genju = fixture(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-land-death-return-declined.mtg"
        ),
        "A cast \"Genju of the Fields\" as $aura targeting $land; A cast \"Volcanic Upheaval\" as $destroy targeting $land hold;",
    );
    let mut departed = genju.clone();
    // Resolve just the destruction spell; the Aura's optional return remains stacked.
    for next in 100..102 {
        let player = departed.project(PlayerId(1)).priority.holder.unwrap();
        let outcome = departed.submit(
            MagicCommandMeta {
                match_id: departed.match_id(),
                command_id: ClientCommandId(next),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: departed.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(departed.project(PlayerId(1)).stack.len(), 1);
    let cases = [
        (
            include_str!("testdata/activated-copy-token-controller-migration-original.mtg"),
            "B activate $source ability printed 1 creating $first;",
        ),
        (
            include_str!("testdata/controlled-creature-pump-locks-count-probe.mtg"),
            "A activate $source ability printed 1 targeting $target hold;",
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/named-token-distinct-graveyard-types.mtg"
            ),
            "A cast \"Tarmogoyf Nest\" as $aura targeting $land; A activate $land ability printed 2 creating $token; A cast \"Fruit of Tizerus\" as $sorcery targeting B hold;",
        ),
    ];
    let engines = cases
        .into_iter()
        .map(|(source, actions)| fixture(source, actions))
        .chain(std::iter::once(departed));
    for (index, engine) in engines.enumerate() {
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine.semantic_reference_graph(viewer).expect("export");
            let graph = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            for accept in [false, true] {
                let mut root = MagicEngine::from_semantic_graph(
                    MatchId([204; 16]),
                    [204; 32],
                    engine.card_pack().clone(),
                    &graph,
                    &truth(&engine, &graph),
                )
                .unwrap_or_else(|error| panic!("case {index}, viewer {viewer:?}: {error:?}"));
                assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
                let mut native = engine.clone();
                settle(&mut root, accept);
                settle(&mut native, accept);
                assert_eq!(
                    root.semantic_reference_graph(viewer).unwrap(),
                    native.semantic_reference_graph(viewer).unwrap(),
                    "case {index}, viewer {viewer:?}, accept {accept}"
                );
            }
        }
    }
}
