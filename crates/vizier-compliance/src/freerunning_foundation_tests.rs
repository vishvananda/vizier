//! Freerunning uses production Oracle compilation and both action adapters.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, parse_input,
};
use vizier_core::{ActorId, ClientCommandId};
use vizier_magic::state::{FreerunningCost, ModeId};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

pub(crate) fn qualifying_damage_records_entitlement_before_casting() {
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/freerunning-assassin.mtg");
    let compiler = CasePackCompiler::for_named_cards(&[
        "Forest",
        "Island",
        "Plains",
        "Mountain",
        "Swamp",
        "Achilles Davenport",
        "Deadeye Duelist",
        "Brotherhood Ambushers",
        "Merieke Ri Berit",
        "Yoked Ox",
        "Sworn Guardian",
        "Fog",
    ])
    .unwrap();
    let parsed = parse_input(source, "freerunning").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture_with_path(fixture, &input, ExecutionPath::Native).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    let engine = &executed.fixture.engine;
    let state = engine.state();
    let player = executed.fixture.players["A"];
    let assassin = engine
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Assassin")
        .expect("registered Assassin");
    let source = state
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                .is_some_and(|id| engine.card_pack().id_for_name("Deadeye Duelist") == Some(id))
        })
        .unwrap()
        .0;
    assert!(
        engine
            .current_characteristics(source)
            .unwrap()
            .type_line
            .subtypes
            .contains(&assassin),
        "source {:?}",
        engine.current_characteristics(source)
    );
    assert!(
        !state.active_instance().players[&player]
            .designations
            .is_empty(),
        "no entitlement: turn {:?}, damage history {:?}",
        engine.project(player).turn,
        state.active_instance().rules_history
    );
    assert_eq!(
        state.active_instance().players[&player].designations[0]
            .kind
            .0,
        27
    );
}

pub(crate) fn foundation_cases_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/freerunning-assassin", 0),
        ("foundation/02-casting/freerunning-commander", 0),
        ("foundation/02-casting/freerunning-wrong-type", 1),
        ("foundation/02-casting/freerunning-noncombat", 1),
        ("foundation/02-casting/freerunning-blocked", 1),
        ("foundation/02-casting/freerunning-prevented", 1),
        ("foundation/02-casting/freerunning-source-left", 0),
        ("foundation/02-casting/freerunning-source-reentered", 0),
        ("foundation/02-casting/freerunning-normal-cost", 0),
    ]);
}

pub(crate) fn cost_election_payment_and_resolution_rebuild_for_both_recipients() {
    use crate::player_view_sequence_tests::{checkpoint, pass, payment, rebuild};
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/freerunning-commander.mtg");
    let compiler = CasePackCompiler::for_named_cards(&[
        "Forest",
        "Island",
        "Plains",
        "Mountain",
        "Swamp",
        "Achilles Davenport",
        "Deadeye Duelist",
        "Brotherhood Ambushers",
        "Merieke Ri Berit",
        "Yoked Ox",
        "Sworn Guardian",
        "Fog",
    ])
    .unwrap();
    let parsed = parse_input(source, "freerunning roots").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(1);
    let executed = execute_fixture_with_path(
        build_fixture(&input, pack).unwrap(),
        &input,
        ExecutionPath::Native,
    )
    .unwrap();
    assert_eq!(executed.report.category, CaseCategory::Legal);
    let mut engine = executed.fixture.engine;
    let player = executed.fixture.players["A"];
    for stage in 0..4 {
        checkpoint(&engine);
        for viewer in engine.players() {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            if (stage == 1 || stage == 2) && viewer != player {
                assert!(
                    graph.pending_modes.is_none() && graph.pending_payment.is_none(),
                    "opponent must not receive private casting choices"
                );
                assert!(
                    matches!(
                        rebuild(&engine, &graph),
                        Err(vizier_magic::SimulationError::IncompleteKnowledge)
                    ),
                    "private uncommitted hand cast requires its decision authority"
                );
                continue;
            }
            let mut rebuilt = rebuild(&engine, &graph)
                .unwrap_or_else(|error| panic!("stage {stage}, viewer {viewer:?}: {error:?}"));
            if stage == 0 {
                cast(&mut rebuilt, player);
            }
            if stage <= 1 {
                choose(&mut rebuilt, player);
            }
            if stage <= 2 {
                payment(&mut rebuilt, true);
            }
            let stack = rebuilt.semantic_reference_graph(viewer).unwrap();
            assert_eq!(
                stack.stack[0]
                    .references
                    .choices
                    .as_ref()
                    .unwrap()
                    .freerunning,
                FreerunningCost::Paid
            );
            pass(&mut rebuilt);
            pass(&mut rebuilt);
            assert!(
                rebuilt
                    .semantic_reference_graph(viewer)
                    .unwrap()
                    .stack
                    .is_empty()
            );
            assert!(rebuilt.state().active_objects().any(|(_, row)| {
                matches!(row.role, vizier_magic::state::ObjectRole::Permanent(_))
                    && row
                        .representation
                        .card_like()
                        .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                        == rebuilt.card_pack().id_for_name("Achilles Davenport")
            }));
        }
        match stage {
            0 => cast(&mut engine, player),
            1 => choose(&mut engine, player),
            2 => payment(&mut engine, true),
            _ => {}
        }
    }
}

#[test]
fn costs_permissions_and_turn_expiry_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/freerunning-variable-cost", 0),
        ("sets/ACR/monastery-raid-ordinary", 0),
        ("foundation/02-casting/freerunning-variable-cost-unpaid", 1),
        ("foundation/02-casting/freerunning-variable-cost-zero", 0),
        ("foundation/02-casting/freerunning-underpayment", 1),
        ("foundation/02-casting/freerunning-other-controller", 1),
        ("foundation/02-casting/freerunning-commander-eligibility", 1),
        ("foundation/02-casting/freerunning-previous-turn", 1),
        (
            "foundation/02-casting/freerunning-current-turn-after-cleanup",
            0,
        ),
        ("foundation/02-casting/freerunning-exile-permission", 0),
    ]);
}

#[test]
fn near_miss_prefixes_are_legal_before_the_cost_refusal() {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Forest",
        "Island",
        "Plains",
        "Mountain",
        "Swamp",
        "Achilles Davenport",
        "Deadeye Duelist",
        "Brotherhood Ambushers",
        "Merieke Ri Berit",
        "Yoked Ox",
        "Sworn Guardian",
        "Fog",
    ])
    .unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/02-casting"
    ));
    for name in [
        "wrong-type",
        "noncombat",
        "blocked",
        "prevented",
        "underpayment",
        "other-controller",
        "commander-eligibility",
        "previous-turn",
    ] {
        let source = std::fs::read_to_string(root.join(format!("freerunning-{name}.mtg"))).unwrap();
        let parsed = parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        input.actions.pop();
        let executed = execute_fixture_with_path(
            build_fixture(&input, pack).unwrap(),
            &input,
            ExecutionPath::Native,
        )
        .unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{name}: {:?}",
            executed.report
        );
        assert!(executed.report.replay_checked);
    }
}

fn cast(engine: &mut MagicEngine, player: vizier_core::PlayerId) {
    let object = engine
        .state()
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == engine.card_pack().id_for_name("Achilles Davenport")
        })
        .unwrap()
        .0;
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(900),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedModes(_)
    ));
}
fn choose(engine: &mut MagicEngine, player: vizier_core::PlayerId) {
    let decision = engine.pending_mode_decision().unwrap();
    crate::player_view_sequence_tests::submit(
        engine,
        player,
        decision.choose_modes(vec![ModeId(2)]).unwrap(),
    );
}

#[test]
fn hypothetical_freerunning_costs_preserve_eligibility_and_payment() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "freerunning-variable-creature-original",
            include_bytes!("testdata/freerunning-variable-creature-original.mtg"),
            include_str!("testdata/freerunning-variable-creature-original.check"),
        ),
        (
            "freerunning-zero-cost",
            include_bytes!("testdata/freerunning-zero-cost.mtg"),
            include_str!("testdata/freerunning-zero-cost.check"),
        ),
        (
            "freerunning-hybrid-cost",
            include_bytes!("testdata/freerunning-hybrid-cost.mtg"),
            include_str!("testdata/freerunning-hybrid-cost.check"),
        ),
    ]);
}
