//! Spectacle's actual life loss, optional payment, and recipient continuations.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, parse_input,
};
use vizier_core::{ActorId, ClientCommandId};
use vizier_magic::state::{ModeId, SpectacleCost};
use vizier_magic::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

pub(crate) fn cost_election_payment_and_resolution_rebuild_for_both_recipients() {
    use crate::player_view_sequence_tests::{checkpoint, pass, payment, rebuild};
    let source = include_str!("../../../compliance/cases/foundation/spectacle/life-loss.mtg");
    let compiler =
        CasePackCompiler::for_named_cards(&["Forest", "Island", "Plains", "Mountain", "Swamp"])
            .unwrap();
    let parsed = parse_input(source, "spectacle roots").unwrap();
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
                    .spectacle,
                SpectacleCost::Paid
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
                        == rebuilt.card_pack().id_for_name("Spikewheel Acrobat")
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

fn cast(engine: &mut MagicEngine, player: vizier_core::PlayerId) {
    let object = engine
        .state()
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(vizier_magic::state::CardLikeRepresentation::card_definition)
                == engine.card_pack().id_for_name("Spikewheel Acrobat")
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

pub(crate) fn life_loss_sources_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/spectacle/life-loss", 0),
        ("foundation/spectacle/life-regained", 0),
        ("foundation/spectacle/paid-life", 0),
        ("foundation/spectacle/noncombat-damage", 0),
        ("foundation/spectacle/combat-damage", 0),
    ]);
}

pub(crate) fn costs_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/spectacle/normal-cost", 0),
        ("foundation/spectacle/ordinary-without-loss", 0),
    ]);
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "unprinted zero spectacle cost",
            include_bytes!("testdata/spectacle/zero-cost.mtg"),
            include_str!("testdata/spectacle/zero-cost.check"),
        ),
        (
            "unprinted hybrid spectacle cost",
            include_bytes!("testdata/spectacle/hybrid-cost.mtg"),
            include_str!("testdata/spectacle/hybrid-cost.check"),
        ),
        (
            "unprinted variable spectacle cost",
            include_bytes!("testdata/spectacle/variable-cost.mtg"),
            include_str!("testdata/spectacle/variable-cost.check"),
        ),
    ]);
}

pub(crate) fn near_misses_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/spectacle/self-loss", 1),
        ("foundation/spectacle/no-loss", 1),
        ("foundation/spectacle/underpayment", 1),
        ("foundation/spectacle/prevented", 1),
        ("foundation/spectacle/previous-turn", 1),
    ]);
}

pub(crate) fn entry_provenance_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/spectacle/paid-entry", 0),
        ("foundation/spectacle/normal-entry", 0),
        ("foundation/spectacle/noncast-entry", 0),
        ("sets/RNA/spikewheel-acrobat", 0),
        ("sets/RNA/skewer-the-critics", 0),
        ("sets/RNA/dead-revels", 0),
        ("sets/RNA/rafter-demon", 0),
    ]);
}

pub(crate) fn near_miss_prefixes_are_legal_before_the_cost_refusal() {
    let compiler = CasePackCompiler::for_named_cards(&["Mountain"]).unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/spectacle"
    ));
    for name in ["self-loss", "underpayment", "prevented", "previous-turn"] {
        let source = std::fs::read_to_string(root.join(format!("{name}.mtg"))).unwrap();
        let parsed = parse_input(&source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        input.actions.pop();
        let executed = execute_fixture_with_path(
            build_fixture(&input, pack).unwrap(),
            &input,
            ExecutionPath::PlayerView,
        )
        .unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{name}: {:?}",
            executed.report
        );
    }
}

#[test]
fn life_loss_preserves_activation_history_and_combat_batch_chains() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/activated-life-payment", 0),
        ("sets/ARB/putrid-leech", 0),
        ("sets/HOB/desolation-prowler", 0),
        ("sets/ICE/soul-kiss", 0),
        ("sets/MIR/sewer-rats", 1),
        ("sets/SNC/cutthroat-contender", 0),
        ("foundation/03-combat/toxic-1", 0),
        ("foundation/03-combat/toxic-additive", 0),
        ("foundation/03-combat/toxic-double-strike", 0),
        ("foundation/03-combat/toxic-trample", 0),
    ]);
}

#[test]
fn repeated_life_payments_keep_distinct_history_and_recipient_roots() {
    use crate::player_view_sequence_tests::{checkpoint, rebuild};
    let source = include_str!("../../../compliance/cases/sets/MIR/sewer-rats.mtg");
    let compiler = CasePackCompiler::for_named_cards(&["Sewer Rats", "Swamp"]).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let parsed = parse_input(source, "repeated life payment prefix").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        input.actions.truncate(3);
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path).unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        let engine = executed.fixture.engine;
        let player = executed.fixture.players["A"];
        let designations = &engine.state().active_instance().players[&player].designations;
        assert_eq!(
            designations.len(),
            4,
            "three activations and one life-loss fact"
        );
        let ids = designations
            .iter()
            .map(|row| row.id)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(ids.len(), designations.len());
        checkpoint(&engine);
        for viewer in engine.players() {
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = rebuild(&engine, &graph).unwrap();
            assert_eq!(rebuilt.semantic_reference_graph(viewer).unwrap(), graph);
        }
    }
}

#[test]
fn hypothetical_spectacle_costs_remain_exact_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "spectacle-zero",
            include_bytes!("testdata/spectacle/zero-cost.mtg"),
            include_str!("testdata/spectacle/zero-cost.check"),
        ),
        (
            "spectacle-hybrid",
            include_bytes!("testdata/spectacle/hybrid-cost.mtg"),
            include_str!("testdata/spectacle/hybrid-cost.check"),
        ),
        (
            "spectacle-variable",
            include_bytes!("testdata/spectacle/variable-cost.mtg"),
            include_str!("testdata/spectacle/variable-cost.check"),
        ),
    ]);
}
