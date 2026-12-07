//! Combined lifecycle proof uses the production compiler and both recipients.
use crate::ExecutionPath;

fn verify_cases(cases: &[&str]) {
    verify_cases_with_observer(cases, false);
}

fn with_unused_monarch_observer(source: &str) -> String {
    source.replacen("definitions {", "definitions {\n  card @monarch_observer { name = \"Generic Dynamic Control Observer\"; types = [enchantment]; subtypes = [aura]; oracle_text = \"Enchant creature\\nWhen this Aura enters, you become the monarch.\\nThe monarch controls enchanted creature.\\nEnchanted creature attacks each combat if able and can't attack you.\"; }", 1)
}

fn verify_cases_with_observer(cases: &[&str], monarch_observer: bool) {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources = cases
        .iter()
        .map(|case| {
            let source =
                std::fs::read_to_string(root.join(format!("compliance/cases/{case}.mtg"))).unwrap();
            if monarch_observer {
                with_unused_monarch_observer(&source).into_bytes()
            } else {
                source.into_bytes()
            }
        })
        .collect::<Vec<_>>();
    let references = sources.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&references).unwrap();
    for (case, source) in cases.iter().zip(&sources) {
        let check =
            std::fs::read_to_string(root.join(format!("compliance/cases/{case}.check"))).unwrap();
        let check = vizier_compliance_core::template::expand_check(
            &check,
            std::str::from_utf8(source).unwrap(),
            None,
        )
        .expect("bound persistence checks");
        let native = execute(source, case, ExecutionPath::Native);
        let recipient = execute(source, case, ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{case}: {output}");
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{case}: missing {expected}\n{output}"
                );
            }
        }
        assert_eq!(native.output, recipient.output, "{case}");
    }
}

#[test]
fn unprinted_temporary_control_scry_two_keeps_resolution_order() {
    let source =
        with_unused_monarch_observer(include_str!("testdata/temporary-control-scry-original.mtg"));
    assert!(source.contains("card @monarch_observer"));
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "temporary-control-scry-two",
        source.as_bytes(),
        include_str!("testdata/temporary-control-scry-original.check"),
    )]);
}

#[test]
fn unprinted_free_temporary_control_ignores_an_unrelated_monarch_observer() {
    let source = with_unused_monarch_observer(include_str!(
        "testdata/temporary-control-activated-original.mtg"
    ));
    assert!(source.contains("card @monarch_observer"));
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "free-temporary-control",
        source.as_bytes(),
        include_str!("testdata/temporary-control-activated-original.check"),
    )]);
}

#[test]
fn persist_conditions_and_exact_successors_agree_for_both_recipients() {
    crate::foundation_persist_vanishing_original_tests::multiple_persist_instances_remains_an_exact_private_case();
    crate::persist_station_packet_review_tests::kitchen_finks_and_trapjaw_kelpie_agree_through_both_recipients();
    crate::persist_station_packet_review_tests::spellduster_and_marauders_agree_through_both_recipients();
    crate::persist_station_packet_review_tests::rendclaw_trow_agrees_through_both_recipients();
    crate::persist_station_packet_review_tests::spellduster_requires_white_mana_an_enchantment_target_and_evades_ground_blockers();
    verify_cases(&[
        "foundation/persist/return",
        "foundation/persist/owner",
        "foundation/persist/minus-counter",
        "foundation/persist/other-counter",
        "foundation/persist/second-death",
        "foundation/persist/graveyard-move",
        "foundation/persist/waits",
        "foundation/persist/bounce",
        "foundation/persist/exile",
        "foundation/persist/no-keyword",
        "foundation/persist/noncreature",
        "foundation/persist/concurrent",
        "foundation/persist/replaced-death",
    ]);
}

#[test]
fn temporary_control_instances_expire_and_do_not_follow_reentry() {
    // An unused dynamic-control ability elsewhere in the same catalog must not
    // invalidate a precomputed untap or erase concurrent/expired control history.
    verify_cases_with_observer(
        &[
            "foundation/05-effects/temporary-control-activated",
            "foundation/05-effects/temporary-control-scry",
            "sets/ALA/sarkhan-vol",
            "sets/OGW/press-into-service",
            "sets/THS/portent-of-betrayal",
            "sets/ZNR/song-mad-treachery-song-mad-ruins",
            "foundation/05-effects/temporary-control-attack",
            "foundation/05-effects/temporary-control-cleanup",
            "foundation/05-effects/temporary-control-concurrent-active",
            "foundation/05-effects/temporary-control-concurrent",
            "foundation/05-effects/temporary-control-reentry",
            "foundation/05-effects/attached-land-animation-retains-existing-creature-types",
        ],
        true,
    );
    crate::persist_station_packet_review_tests::sarkhan_and_song_mad_expire_through_both_recipients(
    );
    crate::persist_station_packet_review_tests::sarkhan_pump_captures_only_current_friendly_creatures_and_shares_loyalty_limit();
    crate::persist_station_packet_review_tests::song_mad_ruins_cannot_make_mana_before_untapping();
    verify_cases(&[
        "foundation/05-effects/temporary-control-concurrent-active",
        "foundation/05-effects/temporary-control-concurrent",
        "foundation/05-effects/temporary-control-reentry",
    ]);
    for slug in ["concurrent", "reentry"] {
        let engine = crate::temporary_control_root_tests::execute(slug, false);
        let haste = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Haste")
            .unwrap();
        for (object, row) in engine.state().active_objects() {
            if matches!(row.role, vizier_magic::state::ObjectRole::Permanent(_)) {
                assert!(
                    !engine
                        .current_characteristics(object)
                        .unwrap()
                        .keywords
                        .contains(&haste),
                    "{slug}: haste followed the expired incarnation"
                );
            }
        }
        if slug == "concurrent" {
            assert_eq!(engine.state().active_effects().count(), 0);
        }
    }
}

#[test]
fn persist_pending_successor_survives_both_recipient_roots() {
    use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
    use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
    let source = include_str!("../../../compliance/cases/foundation/persist/return.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "persist-root.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("cast");
    };
    cast.hold = true;
    let executed =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let mut engine = executed.fixture.engine;
    for command in 100..102 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(command),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state().revision(),
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    assert_eq!(engine.project(PlayerId(1)).stack.len(), 1);
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let graph = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        let mut root = MagicEngine::from_semantic_graph(
            MatchId([201; 16]),
            [202; 32],
            engine.card_pack().clone(),
            &graph,
            &crate::temporary_control_root_tests::hypothesis(&engine, viewer),
        )
        .unwrap();
        assert_eq!(root.project(viewer).stack.len(), 1);
        let mut native = engine.clone();
        for candidate in [&mut native, &mut root] {
            for command in 200..202 {
                let player = candidate.project(PlayerId(1)).priority.holder.unwrap();
                let outcome = candidate.submit(
                    MagicCommandMeta {
                        match_id: candidate.match_id(),
                        command_id: ClientCommandId(command),
                        actor: ActorId(u64::from(player.0)),
                        player,
                        base_revision: candidate.state().revision(),
                        origin: CommandOrigin::Player,
                    },
                    MagicCommand::PassPriority,
                );
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            }
            assert!(candidate.project(viewer).stack.is_empty());
        }
        for observer in engine.players() {
            assert_eq!(
                root.semantic_reference_graph(observer).unwrap(),
                native.semantic_reference_graph(observer).unwrap()
            );
        }
    }
}
