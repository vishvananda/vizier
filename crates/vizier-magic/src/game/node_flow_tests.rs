//! Node-lowered control flow: "you may", "if" and payments inside an
//! ability body (rules 608.2c, 118.12 and 118.12a). Each test loads a card
//! node lowering compiled and plays it through the engine.

use super::node_spell_sequence_tests::{PLAYER, SPELL, count, put_bears_onto_the_battlefield};
use super::test_support::{
    BEARS, CARDS, Driver, FOREST, engine_with_cardpack_and_opening, object_in, oracle_fixture_pack,
};
use crate::state::{DecisionValue, ZoneKind};
use crate::{MagicCommand, MagicEngine, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

const OPPONENT: PlayerId = PlayerId(2);
const COUNTER: &str = "00000000-0000-4000-8000-00000000a002";

fn card(oracle_id: &str, type_line: &str, text: &str) -> String {
    let mut card = serde_json::json!({
        "oracle_id": oracle_id, "name": format!("Flow {oracle_id}"), "layout": "normal",
        "mana_cost": "{0}", "type_line": type_line, "oracle_text": text, "keywords": [],
    });
    if type_line.starts_with("Creature") {
        card["power"] = "1".into();
        card["toughness"] = "1".into();
    }
    card.to_string()
}

fn fixture(oracle: &str) -> &'static str {
    CARDS
        .lines()
        .find(|line| line.contains(oracle))
        .expect("fixture card")
}

/// A game in the first player's main phase. The first player's deck holds
/// only the probe card; the second player's holds bears.
fn game(type_line: &str, text: &str, opening_hand: usize) -> (MagicEngine, Driver) {
    let pack = oracle_fixture_pack(&format!(
        "{}\n{}",
        card(SPELL, type_line, text),
        fixture(BEARS)
    ));
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"node-flow-test01"),
        pack,
        &[SPELL; 40],
        &[BEARS; 40],
        opening_hand,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

/// One answer to a decision of the probe's resolution.
#[derive(Clone, Copy)]
enum Answer {
    Bool(bool),
    FirstObject,
}

/// Cast the probe and pass priority until the stack is empty, answering
/// each decision in turn. Returns how many decisions asked.
fn cast_and_resolve(engine: &mut MagicEngine, driver: &mut Driver, answers: &[Answer]) -> usize {
    let spell = object_in(engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    driver.commit(engine, PLAYER, MagicCommand::CastSpell { object: spell });
    let stack = engine.location(ZoneKind::Stack, None);
    let mut asked = 0;
    for _ in 0..24 {
        if let Some(decision) = engine.pending_value_decision() {
            let Answer::Bool(value) = answers[asked] else {
                panic!("a yes-or-no decision is pending");
            };
            let saved = driver.next_command;
            driver.next_command = engine.pending_command_id().expect("pending command").0;
            let outcome = driver.submit(
                engine,
                decision.player,
                MagicCommand::ChooseValue {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    value: DecisionValue::Bool(value),
                },
                String::new(),
            );
            assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
            driver.next_command = saved + 1;
            asked += 1;
        } else if let Some(decision) = engine.pending_object_choice_decision() {
            // The optional prompt names the resolving object: choosing it
            // accepts, and cancelling declines.
            let command = match answers[asked] {
                Answer::FirstObject | Answer::Bool(true) => MagicCommand::ChooseObject {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    object: decision.candidates[0],
                },
                Answer::Bool(false) => MagicCommand::DecisionCancellation {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                },
            };
            let saved = driver.next_command;
            driver.next_command = engine.pending_command_id().expect("pending command").0;
            let outcome = driver.submit(engine, decision.player, command, String::new());
            assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
            driver.next_command = saved + 1;
            asked += 1;
        } else if engine.objects_in(stack).is_empty() {
            return asked;
        } else {
            driver.pass_holder(engine);
        }
    }
    panic!("the probe did not finish");
}

/// "If you control a creature, draw a card": the condition is read when the
/// instruction is performed, and the branch runs only when it holds.
#[test]
fn an_if_runs_its_branch_only_when_the_condition_holds() {
    for (creature, drawn) in [(false, 0), (true, 1)] {
        let (mut engine, mut driver) =
            game("Sorcery", "If you control a creature, draw a card.", 1);
        if creature {
            put_bears_onto_the_battlefield(&mut engine, PLAYER);
        }
        cast_and_resolve(&mut engine, &mut driver, &[]);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), drawn, "{creature}");
    }
}

/// A count read by the condition sees what earlier instructions did.
#[test]
fn an_if_reads_the_state_the_earlier_instructions_left() {
    let (mut engine, mut driver) = game(
        "Sorcery",
        "Draw a card. If you control a creature, draw two cards.",
        1,
    );
    cast_and_resolve(&mut engine, &mut driver, &[]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 1);
    let (mut engine, mut driver) = game(
        "Sorcery",
        "Draw a card. If you control a creature, draw two cards.",
        1,
    );
    put_bears_onto_the_battlefield(&mut engine, PLAYER);
    cast_and_resolve(&mut engine, &mut driver, &[]);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 3);
}

/// "You may draw a card" waits for the controller; a decline draws nothing.
#[test]
fn an_optional_draw_draws_when_accepted_and_not_when_declined() {
    for (accept, drawn) in [(true, 1), (false, 0)] {
        let (mut engine, mut driver) = game(
            "Creature — Bear",
            "When this creature enters, you may draw a card.",
            1,
        );
        let asked = cast_and_resolve(&mut engine, &mut driver, &[Answer::Bool(accept)]);
        assert_eq!(asked, 1);
        assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), drawn, "{accept}");
    }
}

/// "You may discard a card. If you do, draw a card": the draw follows only a
/// payment that was made.
#[test]
fn if_you_do_follows_a_discard_that_was_made() {
    // Accept: the discard comes first and the draw after it.
    let (mut engine, mut driver) = game(
        "Creature — Bear",
        "When this creature enters, you may discard a card. If you do, draw two cards.",
        3,
    );
    let library = count(&engine, PLAYER, ZoneKind::Library);
    let asked = cast_and_resolve(
        &mut engine,
        &mut driver,
        &[Answer::Bool(true), Answer::FirstObject],
    );
    assert_eq!(asked, 2);
    // Three in hand, one cast, one discarded, two drawn.
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 3);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Library), library - 2);
    // Decline: nothing is discarded or drawn.
    let (mut engine, mut driver) = game(
        "Creature — Bear",
        "When this creature enters, you may discard a card. If you do, draw two cards.",
        3,
    );
    let asked = cast_and_resolve(&mut engine, &mut driver, &[Answer::Bool(false)]);
    assert_eq!(asked, 1);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 2);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Graveyard), 0);
    // An empty hand cannot pay: no decision and no draw.
    let (mut engine, mut driver) = game(
        "Creature — Bear",
        "When this creature enters, you may discard a card. If you do, draw two cards.",
        1,
    );
    let asked = cast_and_resolve(&mut engine, &mut driver, &[]);
    assert_eq!(asked, 0);
    assert_eq!(count(&engine, PLAYER, ZoneKind::Hand), 0);
}

/// "Counter target spell unless its controller pays {1}": the spell's
/// controller pays or the spell is countered (rules 118.12 and 118.12a).
#[test]
fn a_counter_unless_its_controller_pays_resolves_both_ways() {
    for paid in [true, false] {
        let pack = oracle_fixture_pack(&format!(
            "{}\n{}\n{}",
            card(SPELL, "Instant", "Draw a card."),
            card(
                COUNTER,
                "Instant",
                "Counter target spell unless its controller pays {1}."
            ),
            fixture(FOREST)
        ));
        let mut engine = engine_with_cardpack_and_opening(
            MatchId(*b"node-flow-pay-01"),
            pack,
            &[FOREST, SPELL, SPELL, SPELL, SPELL, SPELL],
            &[COUNTER; 6],
            6,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let forest = object_in(&engine, Some(PLAYER), ZoneKind::Hand, FOREST);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::PlayLand { object: forest },
        );
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: spell },
        );
        driver.commit(&mut engine, PLAYER, MagicCommand::PassPriority);
        let target = *engine.stack_objects().last().expect("the spell");
        let counter = object_in(&engine, Some(OPPONENT), ZoneKind::Hand, COUNTER);
        driver.cast_target(&mut engine, OPPONENT, counter, Target::Object(target));
        driver.commit(&mut engine, OPPONENT, MagicCommand::PassPriority);
        let MagicOutcome::SuspendedPayment(payment) = driver.pass_holder(&mut engine) else {
            panic!("the countered spell's controller is asked to pay");
        };
        assert_eq!(payment.player, PLAYER);
        let answer = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: if paid {
                crate::ManaPaymentChoice::auto_pay()
            } else {
                crate::ManaPaymentChoice::Cancel
            },
        };
        driver.commit(&mut engine, PLAYER, answer);
        assert_eq!(engine.stack_objects().contains(&target), paid, "{paid}");
        assert!(engine.pending_payment().is_none());
    }
}
