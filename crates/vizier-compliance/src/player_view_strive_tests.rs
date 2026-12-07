//! Strive reuses the issued cast/payment and retained-cost recipient contracts.
use crate::player_view_retained_cost_tests::{
    compare_cases,
    roots::{held_case, truth},
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

#[test]
fn costs_targets_and_blocking_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/strive-zero-targets", 0),
        ("foundation/02-casting/strive-one-target", 0),
        ("foundation/02-casting/strive-multiple-targets", 0),
        ("foundation/02-casting/strive-generic-cost", 0),
        ("foundation/02-casting/strive-multicolor-cost", 0),
        ("foundation/02-casting/strive-no-cost", 0),
        ("foundation/02-casting/strive-untargeted", 0),
        ("foundation/02-casting/strive-expires", 0),
        ("foundation/02-casting/strive-cant-block-first", 1),
        ("foundation/02-casting/strive-cant-block-second", 1),
        ("foundation/02-casting/strive-cant-block-third", 1),
        ("foundation/02-casting/strive-insufficient-mana", 1),
        ("foundation/02-casting/strive-wrong-color", 1),
        ("foundation/02-casting/strive-duplicate-target", 1),
        ("foundation/02-casting/strive-noncreature-target", 1),
        ("foundation/02-casting/strive-partial-resolution", 1),
    ]);
    // Public fixtures use admitted Blinding Flare; keep the unprinted generic,
    // multicolor, and zero-surcharge variants paired here.
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "strive-generic-cost-original",
            include_bytes!("testdata/strive-generic-cost-original.mtg").as_slice(),
            include_str!("testdata/strive-generic-cost-original.check"),
        ),
        (
            "strive-multicolor-cost-original",
            include_bytes!("testdata/strive-multicolor-cost-original.mtg").as_slice(),
            include_str!("testdata/strive-multicolor-cost-original.check"),
        ),
        (
            "strive-no-cost-original",
            include_bytes!("testdata/strive-no-cost-original.mtg").as_slice(),
            include_str!("testdata/strive-no-cost-original.check"),
        ),
    ]);
}

fn resolve(engine: &mut MagicEngine) {
    for next in 1_000..1_002 {
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority");
        let result = engine.submit(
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
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
}

pub(crate) fn announced_cost_and_effects_roundtrip_and_rebuild_for_both_recipients() {
    for (source, targets, increases) in [
        (
            include_str!("../../../compliance/cases/foundation/02-casting/strive-zero-targets.mtg"),
            0,
            0,
        ),
        (
            include_str!("../../../compliance/cases/foundation/02-casting/strive-one-target.mtg"),
            1,
            0,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/strive-multiple-targets.mtg"
            ),
            3,
            1,
        ),
        (
            include_str!("../../../compliance/cases/foundation/02-casting/strive-generic-cost.mtg"),
            3,
            1,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/02-casting/strive-multicolor-cost.mtg"
            ),
            2,
            1,
        ),
        (
            include_str!("../../../compliance/cases/foundation/02-casting/strive-no-cost.mtg"),
            1,
            0,
        ),
        (
            include_str!("testdata/strive-generic-cost-original.mtg"),
            3,
            1,
        ),
        (
            include_str!("testdata/strive-multicolor-cost-original.mtg"),
            3,
            1,
        ),
        (include_str!("testdata/strive-no-cost-original.mtg"), 3, 0),
    ] {
        let held = held_case(source);
        let restored = MagicEngine::from_serialization_record(
            held.card_pack().clone(),
            held.serialization_record(),
        )
        .expect("checkpoint");
        assert_eq!(restored.serialization_record(), held.serialization_record());
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = held
                .semantic_reference_graph(viewer)
                .expect("paid cost export");
            assert_eq!(graph.stack[0].references.target_groups[0].len(), targets);
            let locked = graph.stack[0]
                .references
                .paid_cost
                .as_ref()
                .expect("paid")
                .locked
                .as_ref()
                .expect("locked cost");
            assert_eq!(locked.increases.len(), increases);
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).expect("encode"),
                held.card_pack(),
            )
            .expect("decode");
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([171; 16]),
                [171; 32],
                held.card_pack().clone(),
                &decoded,
                &truth(&held, &graph),
            )
            .expect("independent root");
            assert_eq!(
                root.semantic_reference_graph(viewer)
                    .expect("re-export")
                    .stack,
                graph.stack
            );
            let mut native = held.clone();
            resolve(&mut native);
            resolve(&mut root);
            for recipient in [PlayerId(1), PlayerId(2)] {
                let native = native
                    .semantic_reference_graph(recipient)
                    .expect("native effects");
                let rebuilt = root
                    .semantic_reference_graph(recipient)
                    .expect("rebuilt effects");
                assert!(native.stack.is_empty() && rebuilt.stack.is_empty());
                assert_eq!(native.players, rebuilt.players);
                assert_eq!(native.effects.len(), targets);
                assert_eq!(native.effects, rebuilt.effects);
                let mut resolved_root = MagicEngine::from_semantic_graph(
                    MatchId([172; 16]),
                    [172; 32],
                    held.card_pack().clone(),
                    &rebuilt,
                    &truth(&root, &rebuilt),
                )
                .expect("resolved rule-effect root");
                assert_eq!(
                    resolved_root
                        .semantic_reference_graph(recipient)
                        .expect("resolved re-export")
                        .effects,
                    rebuilt.effects
                );
                resolve(&mut resolved_root);
            }
        }
    }
}

#[test]
fn refused_payments_and_targets_leave_resources_unchanged() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .expect("compiler");
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/02-casting/strive-insufficient-mana.mtg"
        ),
        include_str!("../../../compliance/cases/foundation/02-casting/strive-wrong-color.mtg"),
        include_str!("../../../compliance/cases/foundation/02-casting/strive-duplicate-target.mtg"),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/strive-noncreature-target.mtg"
        ),
    ] {
        let parsed = crate::parse_input(source, "atomic strive").expect("parse");
        let pack = compiler.compile_fixture(&parsed).expect("compile");
        let input = crate::elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = crate::build_fixture(&input, pack).expect("fixture");
        let before = fixture.engine.serialization_record().state;
        let executed = crate::execute_fixture(fixture, &input).expect("refusal");
        assert_eq!(executed.report.category, crate::CaseCategory::Illegal);
        assert_eq!(executed.fixture.engine.serialization_record().state, before);
    }
}

#[test]
fn exemplar_rejects_blocking_only_after_cast_and_attack_succeed() {
    // The fixture compiler imports supported catalog names only. Use the exact
    // Oracle definition already embedded beside this pending catalog exemplar.
    let source = include_str!("../../../compliance/cases/sets/JOU/blinding-flare.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Blinding Flare",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .expect("compiler");
    let parsed = crate::parse_input(source, "Blinding Flare").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("exact Oracle");
    let input = crate::elaborate_input(parsed, &pack).expect("elaborate");
    let fixture = crate::build_fixture(&input, pack).expect("fixture");
    let executed = crate::execute_fixture(fixture, &input).expect("execute");
    assert_eq!(executed.report.category, crate::CaseCategory::Illegal);
    assert_eq!(executed.report.outcomes.len(), 3);
    let mut run =
        crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).expect("session");
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source.as_bytes(), "Blinding Flare", path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}
