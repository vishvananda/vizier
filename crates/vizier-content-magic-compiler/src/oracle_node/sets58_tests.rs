//! Readings of filters, sets and values.

/// The receipt of an exile holds the cards that reached exile, so a test of
/// their card type needs no zone of its own (rule 406.2). A state that only a
/// permanent has still refuses.
#[test]
fn a_card_type_of_the_cards_that_a_move_exiled() {
    let compile = |test: &str| {
        let text = format!(
            "At the beginning of your upkeep, exile the top two cards of your library. You may \
             play them this turn. If you exiled {test} card this way, create a Treasure token. \
             If you exiled {test} card this way, create a 3/1 red Dinosaur creature token."
        );
        crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(
                &serde_json::from_value(serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-000000000058",
                    "name": "Node Probe",
                    "layout": "normal",
                    "mana_cost": "{R}",
                    "type_line": "Creature — Dinosaur",
                    "power": "1",
                    "toughness": "1",
                    "oracle_text": text,
                }))
                .unwrap(),
                &crate::default_ruleset().unwrap(),
            )
    };
    for test in ["a land", "a nonland"] {
        let (path, result) = compile(test);
        assert!(result.is_ok(), "{test}: {path:?} {result:?}");
    }
    let (_, result) = compile("a tapped");
    assert!(result.is_err(), "{result:?}");
}

/// Lower one text as a creature.
fn creature(text: &str) {
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000059",
                "name": "Node Probe",
                "layout": "normal",
                "mana_cost": "{G}",
                "type_line": "Creature — Beast",
                "power": "1",
                "toughness": "1",
                "oracle_text": text,
            }))
            .unwrap(),
            &crate::default_ruleset().unwrap(),
        );
    assert!(result.is_ok(), "{text}: {path:?} {result:?}");
}

/// "That creature" of a block names the other creature of the pair, whose
/// attachments the instruction reads (rule 608.2h).
#[test]
fn the_auras_of_a_blocker() {
    creature(
        "Whenever this creature blocks or becomes blocked by a creature, destroy all Auras \
         attached to that creature.",
    );
}

/// A guard reads the Adventure that an exiled card shows (rule 715.2).
#[test]
fn an_adventure_in_exile_guards_a_static_ability() {
    creature("This creature has haste as long as you own a card in exile that has an Adventure.");
}

/// A computed number of extra turns is one instruction (rule 500.7).
#[test]
fn an_extra_turn_for_each_of_a_number() {
    creature(
        "Remove all +1/+1 counters from this creature: For each five counters removed this way, \
         take an extra turn after this one.",
    );
    creature(
        "{T}: Flip five coins. Take an extra turn after this one for each coin that comes up heads.",
    );
}

/// The number of players bounds the announced X of a spell (rule 107.3a).
#[test]
fn an_x_that_the_number_of_players_bounds() {
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(
            &serde_json::from_value(serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000060",
                "name": "Node Probe",
                "layout": "normal",
                "mana_cost": "{X}{G}{G}",
                "type_line": "Sorcery",
                "oracle_text": "X can't be greater than the number of players in the game.\nDraw X cards.",
            }))
            .unwrap(),
            &crate::default_ruleset().unwrap(),
        );
    assert!(result.is_ok(), "{path:?} {result:?}");
}
