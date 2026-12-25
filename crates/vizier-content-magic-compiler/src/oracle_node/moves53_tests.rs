//! Reads of the objects that an earlier instruction moved.
use vizier_rules::Program;

fn compile(oracle_text: &str) -> Option<Program> {
    compiled("Sorcery", oracle_text)
}

fn compiled(type_line: &str, oracle_text: &str) -> Option<Program> {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f053",
        "name": "Node Probe",
        "layout": "normal",
        "mana_cost": "{1}",
        "type_line": type_line,
        "oracle_text": oracle_text,
        "keywords": [],
    }))
    .expect("card source");
    let rules = crate::default_ruleset().expect("ruleset");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let (_, result) = compiler.compile_with_path(&source, &rules);
    result.ok().map(|card| card.abilities[0].program.clone())
}

fn verified(oracle_text: &str) -> Program {
    let Some(program) = compile(oracle_text) else {
        panic!("refused: {oracle_text}")
    };
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    program
}

#[test]
fn a_second_choice_among_milled_cards_follows_the_first_move() {
    verified(
        "Mill five cards. You may put a creature card and/or a land card from among them \
         into your hand.",
    );
}

#[test]
fn a_count_of_milled_cards_is_not_refused_after_a_card_moved() {
    verified(
        "Mill a card. You may put a land card milled this way into your hand. You gain 2 \
         life if a Lesson card is milled this way.",
    );
}

#[test]
fn a_count_over_every_pass_of_a_repeated_process_is_refused() {
    assert!(
        compile(
            "Exile the top card of your library. Exile the top card of your library. Exile \
             the top card of your library. If the last card exiled isn't a land card, repeat \
             this process. Create a 1/1 red Warrior creature token for each nonland card \
             exiled this way."
        )
        .is_none()
    );
}

#[test]
fn later_instructions_read_the_cards_of_a_hand_that_was_seen() {
    for text in [
        "Look at target player's hand and choose up to two cards from it. That player \
         discards those cards.",
        "Target player reveals three cards from their hand. You choose two of them. That \
         player discards those cards.",
        "Target player reveals two cards at random from their hand, then discards each \
         nonland card revealed this way.",
    ] {
        verified(text);
    }
}

#[test]
fn the_one_revealed_card_is_a_new_permanent_that_can_gain_haste() {
    let program = compiled(
        "Enchantment",
        "At the beginning of your upkeep, reveal the top card of your library. If it's a \
         creature card, put it onto the battlefield. That creature gains haste until end of \
         turn. Sacrifice it at the beginning of the next end step.",
    );
    assert!(program.is_some());
}
