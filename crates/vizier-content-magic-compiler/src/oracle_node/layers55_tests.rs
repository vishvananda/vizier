//! Accepted readings and near misses of entry changes and static abilities.
use super::{CompilePath, tests::probe_source};

fn compiles(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    if path == CompilePath::Node {
        result.map_err(|refusal| format!("{refusal:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

#[test]
fn a_kicked_entry_runs_an_operation_that_asks_nothing() {
    let text = "Kicker {U} (You may pay an additional {U} as you cast this spell.)\n\
                As this creature enters, if it was kicked, mill four cards. (To mill a \
                card, put the top card of your library into your graveyard.)";
    compiles("Creature — Leech Horror", text).unwrap();

    // A draw is not one of the operations that the entry runs.
    let draws = "Kicker {U} (You may pay an additional {U} as you cast this spell.)\n\
                 As this creature enters, if it was kicked, draw a card.";
    assert!(compiles("Creature — Leech Horror", draws).is_err());
}

#[test]
fn an_announced_exiled_card_is_shuffled_into_its_library() {
    let text = "When this creature enters, choose target face-up exiled card. Its \
                owner shuffles it into their library.";
    compiles("Creature — Elf Shaman", text).unwrap();
}

#[test]
fn a_group_attack_on_planeswalkers_is_observed() {
    let yours = "Whenever an opponent attacks a planeswalker you control with one or \
                 more creatures, this enchantment deals 2 damage to that player and you \
                 gain 2 life.";
    compiles("Legendary Enchantment", yours).unwrap();
    let both = "Whenever you attack a player or planeswalker with one or more \
                creatures with power 1 or less, draw a card.";
    compiles("Creature — Cat", both).unwrap();
}
