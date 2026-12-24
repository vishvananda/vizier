//! Every wait of a resolution rebuilds at both boundaries: the recipient root
//! offers the same answers as the game and reaches the same result.
use super::library_inspection::{assert_parity, graph_and_bindings, independent};
use crate::game::test_support::Driver;
use crate::game::{MagicCommand, Target};
use crate::state::ZoneKind;
use crate::{
    CardPack, HypotheticalPosition, MagicEngine, PuzzleCard, PuzzleSetup, SimulationTransition,
};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007c01","name":"Generic Index","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Look at the top five cards of your library, then put them back in any order."}
{"oracle_id":"00000000-0000-4000-8000-000000007c02","name":"Generic Preordain","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Scry 2, then draw a card."}
{"oracle_id":"00000000-0000-4000-8000-000000007c03","name":"Generic Creativity","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target player draws cards equal to the number of cards in their hand, then discards that many cards."}
{"oracle_id":"00000000-0000-4000-8000-000000007c04","name":"Generic Ringleading","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Reveal the top four cards of your library. Put all Goblin cards revealed this way into your hand and the rest on the bottom of your library in any order."}
{"oracle_id":"00000000-0000-4000-8000-000000007c05","name":"Generic Price","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Look at the top four cards of your library. Put two of them into your hand and the rest on the bottom of your library in any order. You lose 2 life."}
{"oracle_id":"00000000-0000-4000-8000-000000007c06","name":"Generic Contact","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Roll a d20.\n1—9 | Scry 1, then draw a card.\n10—19 | Scry 2, then draw a card.\n20 | Scry 3, then draw a card."}
{"oracle_id":"00000000-0000-4000-8000-000000007c11","name":"Generic Goblin","layout":"normal","mana_cost":"{0}","type_line":"Creature — Goblin","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000007c12","name":"Generic Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000007c13","name":"Generic Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}."}"#;

/// The spell of player 1 with two cards in hand and five in the library.
fn waiting(spell: &str, target: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let cards = [
        (spell, ZoneKind::Hand),
        ("Generic Bear", ZoneKind::Hand),
        ("Generic Land", ZoneKind::Hand),
        ("Generic Land", ZoneKind::Library),
        ("Generic Goblin", ZoneKind::Library),
        ("Generic Bear", ZoneKind::Library),
        ("Generic Goblin", ZoneKind::Library),
        ("Generic Land", ZoneKind::Library),
    ]
    .map(|(name, zone)| PuzzleCard {
        definition: pack.id_for_name(name).expect(name),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let definition = pack.id_for_name(spell).expect(spell);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([243; 16]),
        [244; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let object = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .expect("spell in hand");
    let mut driver = Driver::new();
    if target {
        driver.cast_target(
            &mut engine,
            PlayerId(1),
            object,
            Target::Player(PlayerId(1)),
        );
    } else {
        driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
    }
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    // A wait after a draw reports the draw as committed, so only the record
    // of the pause shows that the resolution waits.
    assert!(engine.in_flight.is_some(), "{spell} must wait: {outcome:?}");
    engine
}

/// Compare both boundaries at each wait and follow the first answer.
fn every_wait(spell: &str, target: bool) -> usize {
    let mut engine = waiting(spell, target);
    let mut waits = 0;
    while engine.in_flight.is_some() {
        waits += 1;
        assert!(waits <= 8, "{spell} does not finish");
        let (graph, bindings) = graph_and_bindings(&engine);
        let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
        let root = independent(&engine, &graph);
        let answers = native.pending_answers(128).expect("answers");
        assert_eq!(answers, root.pending_answers(128).expect("root answers"));
        let answer = answers.choices.first().expect("an answer").clone();
        let SimulationTransition::Complete {
            position: actual, ..
        } = native.fork_after_answer(&answer, 100_000).expect("answer")
        else {
            panic!("{spell}: the answer did not finish its boundary");
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = root
            .fork_after_answer(&answer, 100_000)
            .expect("root answer")
        else {
            panic!("{spell}: the root answer did not finish its boundary");
        };
        assert_parity(&actual, &restored);
        engine = *actual.engine;
    }
    waits
}

#[test]
fn roots_follow_a_look_and_order() {
    assert!(every_wait("Generic Index", false) >= 1);
}

#[test]
fn roots_follow_a_scry_before_a_draw() {
    assert!(every_wait("Generic Preordain", false) >= 1);
}

#[test]
fn roots_follow_a_discard_after_a_counted_draw() {
    assert!(every_wait("Generic Creativity", true) >= 1);
}

#[test]
fn roots_follow_the_order_of_revealed_cards() {
    assert!(every_wait("Generic Ringleading", false) >= 1);
}

#[test]
fn roots_follow_two_waits_of_one_look() {
    assert!(every_wait("Generic Price", false) >= 2);
}

#[test]
fn roots_follow_a_scry_in_a_row_of_a_die_table() {
    assert!(every_wait("Generic Contact", false) >= 1);
}
