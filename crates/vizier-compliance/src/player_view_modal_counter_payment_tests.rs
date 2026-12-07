//! The current occurrence is necessary even when two payments share a target.
use vizier_core::ActorId;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

use crate::player_view_sequence_tests::{pass, payment, rebuild};

const SOURCE: &str = include_str!(
    "../../../compliance/cases/foundation/06-stack/mystic-confluence-repeated-payment.mtg"
);

fn first_occurrence() -> MagicEngine {
    let source = SOURCE
        .split_once("  B pass priority;")
        .unwrap()
        .0
        .to_owned()
        + "}\n";
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Mystic Confluence",
        "Lightning Bolt",
        "Urza's Bauble",
        "Mountain",
        "Island",
    ])
    .unwrap();
    let parsed = crate::parse_input(&source, "mystic-first-payment.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    let mut engine = executed.fixture.engine;
    pass(&mut engine);
    engine
}

#[test]
fn modal_counter_payment_roots_refuse_false_occurrences_and_stale_answers() {
    let mut engine = first_occurrence();
    let first = engine.pending_payment().unwrap();
    let payer = first.player;
    let other = engine
        .players()
        .into_iter()
        .find(|player| *player != payer)
        .unwrap();
    let first_graph = engine.semantic_reference_graph(payer).unwrap();
    assert_eq!(
        first_graph.pending_payment.as_ref().unwrap().mode_position,
        Some(1)
    );
    let mut root = rebuild(&engine, &first_graph).unwrap();
    payment(&mut engine, true);
    payment(&mut root, true);

    let payer_graph = engine.semantic_reference_graph(payer).unwrap();
    let offer = payer_graph.pending_payment.as_ref().unwrap();
    assert_eq!(offer.mode_position, Some(2));
    assert_eq!(payer_graph.stack.len(), 2);
    assert_eq!(root.semantic_reference_graph(payer).unwrap(), payer_graph);
    let foreign = engine.semantic_reference_graph(other).unwrap();
    assert!(foreign.pending && foreign.pending_payment.is_none());
    let mut forged = foreign;
    forged.pending_payment = Some(offer.clone());
    assert!(rebuild(&engine, &forged).is_err());

    for position in [None, Some(3), Some(4)] {
        let mut forged = payer_graph.clone();
        forged.pending_payment.as_mut().unwrap().mode_position = position;
        assert!(
            rebuild(&engine, &forged).is_err(),
            "accepted malformed occurrence {position:?}"
        );
    }
    let mut forged = payer_graph.clone();
    forged.pending_payment.as_mut().unwrap().decision_player = other;
    assert!(rebuild(&engine, &forged).is_err());

    let second = engine.pending_payment().unwrap();
    assert_ne!(first.id, second.id);
    let stale = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine.pending_command_id().unwrap(),
            actor: ActorId(u64::from(payer.0)),
            player: payer,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        MagicCommand::ChoosePayment {
            decision_id: first.id,
            decision_revision: first.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(stale, MagicOutcome::Rejected(_)));
    assert_eq!(engine.pending_payment().unwrap().id, second.id);
}
