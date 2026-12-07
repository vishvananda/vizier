//! Independent player-loop roots preserve committed ante and hidden libraries.
use vizier_core::{MatchId, PlayerId};
use vizier_magic::state::DecisionValue;
use vizier_magic::{
    MagicCommand, MagicEngine, ManaPaymentChoice, PaymentSelection, SemanticReferenceGraph,
};
use vizier_magic_wire::encode_reference_graph;

use crate::player_view_sequence_tests::{checkpoint, pass, ready, rebuild, submit, truth};

const REBIRTH: &str = include_str!("../../../compliance/cases/sets/LEG/rebirth.mtg");

#[test]
fn player_loop_scalar_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/LEG/rebirth", 0)]);
}

fn setup(controller: &str, third: bool) -> String {
    // Separate independent-root fixture; the canonical test executes every
    // original action. Pay one explicit pool selection here, without ranking.
    let mut source = REBIRTH
        .split_once("\nactions {")
        .unwrap()
        .0
        .replace(
            "owner = A; controller = A",
            &format!("owner = {controller}; controller = {controller}"),
        )
        .replace("mana A", &format!("mana {controller}"));
    if third {
        source = source.replace("player B { life = 17; }", "player B { life = 17; }\n  player C { life = 11; }\n  zone C.library bottom_to_top { card \"Plains\" as $c_top; }");
    }
    source + &format!("\nactions {{ {controller} pass priority; }}\n")
}

fn first_choice(source: &str, controller: &str) -> MagicEngine {
    let mut fixture = ready(source);
    let player = fixture.players[controller];
    for _ in 0..fixture.engine.players().len() {
        if crate::fixture_projection::rules_view(&fixture.engine, player)
            .priority
            .holder
            == Some(player)
        {
            break;
        }
        pass(&mut fixture.engine);
    }
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::CastSpell {
            object: fixture.objects["rebirth"],
        },
    );
    let payment = fixture.engine.pending_payment().unwrap();
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0; 6],
                ..Default::default()
            }),
        },
    );
    for _ in 0..fixture.engine.players().len() {
        if fixture.engine.pending_value_decision().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    assert!(fixture.engine.pending_value_decision().is_some());
    checkpoint(&fixture.engine)
}

fn answer(engine: &mut MagicEngine, accepted: bool) {
    let pending = engine.pending_value_decision().unwrap();
    submit(
        engine,
        pending.player,
        MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::Bool(accepted),
        },
    );
}

fn assert_graphs(native: &MagicEngine, root: &MagicEngine) {
    for viewer in native.players() {
        assert_eq!(
            native.semantic_reference_graph(viewer).unwrap(),
            root.semantic_reference_graph(viewer).unwrap()
        );
    }
}

fn every_prefix(engine: &MagicEngine, index: usize) {
    let Some(pending) = engine.pending_value_decision() else {
        assert_eq!(index, engine.players().len());
        return;
    };
    let graph = engine.semantic_reference_graph(pending.player).unwrap();
    let choice = graph
        .pending_value_choice
        .as_ref()
        .expect("independent player-loop choice");
    let progress = choice.player_iteration.as_ref().unwrap();
    assert_eq!(progress.index as usize, index);
    assert_eq!(progress.players.len(), engine.players().len());
    assert!(
        choice.prior.is_empty() && choice.historical_queries.is_empty() && !choice.committed_prefix
    );
    let root = rebuild(engine, &graph).expect("independent current iteration");
    assert_graphs(engine, &root);
    checkpoint(&root);
    for accepted in [false, true] {
        let mut native = checkpoint(engine);
        let mut rebuilt = checkpoint(&root);
        answer(&mut native, accepted);
        answer(&mut rebuilt, accepted);
        assert_graphs(&native, &rebuilt);
        every_prefix(&native, index + 1);
    }
}

#[test]
fn player_loop_scalar_rebuilds_every_two_player_answer_prefix() {
    for controller in ["A", "B"] {
        every_prefix(&first_choice(&setup(controller, false), controller), 0);
    }
}

#[test]
fn player_loop_scalar_rebuilds_every_three_player_answer_prefix() {
    for controller in ["A", "B"] {
        every_prefix(&first_choice(&setup(controller, true), controller), 0);
    }
}

#[test]
fn player_loop_scalar_hides_top_cards_before_each_answer() {
    let source = setup("A", false);
    let mut twins = [
        first_choice(&source, "A"),
        first_choice(
            &source
                .replace("\"Mountain\"", "\"Plains\"")
                .replace("\"Island\"", "\"Swamp\""),
            "A",
        ),
    ];
    for _ in 0..2 {
        assert_graphs(&twins[0], &twins[1]);
        for engine in &mut twins {
            let viewer = engine.pending_value_decision().unwrap().player;
            let graph = engine.semantic_reference_graph(viewer).unwrap();
            let mut root = rebuild(engine, &graph).expect("private top is only a hypothesis");
            answer(engine, false);
            answer(&mut root, false);
            assert_graphs(engine, &root);
        }
    }
    assert_graphs(&twins[0], &twins[1]);
}

#[test]
fn player_loop_scalar_rejects_forged_iteration_and_history() {
    let mut engine = first_choice(&setup("A", true), "A");
    answer(&mut engine, true);
    let viewer = engine.pending_value_decision().unwrap().player;
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let corruptions: [fn(&mut SemanticReferenceGraph); 6] = [
        |g| {
            g.pending_value_choice
                .as_mut()
                .unwrap()
                .player_iteration
                .as_mut()
                .unwrap()
                .index = 0;
        },
        |g| {
            g.pending_value_choice
                .as_mut()
                .unwrap()
                .player_iteration
                .as_mut()
                .unwrap()
                .players
                .swap(0, 2);
        },
        |g| {
            g.pending_value_choice
                .as_mut()
                .unwrap()
                .player_iteration
                .as_mut()
                .unwrap()
                .players[0] = PlayerId(99);
        },
        |g| {
            g.pending_value_choice.as_mut().unwrap().player_iteration = None;
        },
        |g| {
            g.pending_value_choice
                .as_mut()
                .unwrap()
                .prior
                .push(DecisionValue::Bool(true));
        },
        |g| {
            g.pending_value_choice.as_mut().unwrap().committed_prefix = true;
        },
    ];
    for corrupt in corruptions {
        let mut forged = graph.clone();
        corrupt(&mut forged);
        assert!(rebuild(&engine, &forged).is_err());
    }
    for duplicate in [false, true] {
        let mut forged = graph.clone();
        let progress = forged
            .pending_value_choice
            .as_mut()
            .unwrap()
            .player_iteration
            .as_mut()
            .unwrap();
        if duplicate {
            progress.players[0] = progress.players[1];
        } else {
            progress.index = u32::MAX;
        }
        assert!(encode_reference_graph(&forged).is_err());
        // Direct root admission must also refuse malformed progress, even if
        // a caller bypasses the wire codec. No host checkpoint is supplied.
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([245; 16]),
                [245; 32],
                engine.card_pack().clone(),
                &forged,
                &truth(&engine, &graph)
            )
            .is_err()
        );
    }
}

#[test]
fn player_loop_scalar_skips_empty_libraries_without_replaying_other_players() {
    let source = setup("A", true);
    for absent in [
        "  zone A.library bottom_to_top {\n    card \"Swamp\" as $a_bottom;\n    card \"Mountain\" as $a_top;\n  }\n",
        "  zone B.library bottom_to_top {\n    card \"Forest\" as $b_bottom;\n    card \"Island\" as $b_top;\n  }\n",
        "  zone C.library bottom_to_top { card \"Plains\" as $c_top; }\n",
    ] {
        assert!(source.contains(absent));
        let mut engine = first_choice(&source.replace(absent, ""), "A");
        let mut answers = 0;
        while let Some(pending) = engine.pending_value_decision() {
            let graph = engine.semantic_reference_graph(pending.player).unwrap();
            let mut root = rebuild(&engine, &graph).expect("empty players are skipped");
            assert_graphs(&engine, &root);
            for accepted in [false, true] {
                let mut native = checkpoint(&engine);
                let mut rebuilt = checkpoint(&root);
                answer(&mut native, accepted);
                answer(&mut rebuilt, accepted);
                assert_graphs(&native, &rebuilt);
            }
            answer(&mut engine, true);
            answer(&mut root, true);
            assert_graphs(&engine, &root);
            answers += 1;
        }
        assert_eq!(answers, 2);
    }
}

#[test]
fn bounded_draw_payoff_rejects_a_forged_life_replacement_count() {
    let source =
        include_str!("../../../compliance/cases/foundation/bounded-draw/truce-lich-payoff.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Island",
        "Lich",
        "Grave-Shell Scarab",
        "Truce",
    ])
    .expect("printed payoff cards");
    let parsed =
        crate::parse_input(source, "truce-lich-payoff.mtg").expect("printed payoff fixture");
    let pack = compiler
        .compile_fixture(&parsed)
        .expect("printed payoff pack");
    let mut input = crate::elaborate_input(parsed, &pack).expect("resolved payoff fixture");
    input.actions.truncate(1);
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions[0].kind.as_mut()
    else {
        panic!("printed Truce cast")
    };
    cast.hold = true;
    let fixture = crate::build_fixture(&input, pack).expect("initial Truce position");
    let executed = crate::execute_fixture(fixture, &input).expect("Truce on the stack");
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let mut engine = executed.fixture.engine;
    let a = executed.fixture.players["A"];
    let b = executed.fixture.players["B"];
    pass(&mut engine);
    pass(&mut engine);
    for (player, count) in [(a, 1), (b, 0)] {
        let choice = engine.pending_variable_decision().expect("draw quantity");
        assert_eq!(choice.player, player);
        submit(&mut engine, player, choice.choose_x(count.into()).unwrap());
    }
    let choice = engine
        .pending_replacement_decision()
        .expect("initial draw replacement");
    submit(&mut engine, a, choice.choose(0).unwrap());
    let graph = engine
        .semantic_reference_graph(a)
        .expect("Truce payoff recipient");
    assert_eq!(
        graph
            .players
            .iter()
            .find(|row| row.id == b)
            .unwrap()
            .life
            .get(),
        24
    );
    let root = rebuild(&engine, &graph).expect("independent Truce payoff root");
    assert_eq!(root.semantic_reference_graph(a).unwrap(), graph);

    let mut forged = graph;
    let progress = forged
        .bounded_draw_progress
        .as_mut()
        .expect("carried draw payoff");
    let row = &mut progress.participants[usize::from(progress.payoff_index.unwrap())];
    let payoff = row.payoff.as_mut().unwrap();
    assert_eq!(payoff.count, 2);
    payoff.count = 3;
    forged
        .pending_draw_replacement
        .as_mut()
        .unwrap()
        .remaining_draws = Some(3);
    assert!(matches!(
        rebuild(&engine, &forged),
        Err(vizier_magic::SimulationError::InvalidObservation)
    ));
}
