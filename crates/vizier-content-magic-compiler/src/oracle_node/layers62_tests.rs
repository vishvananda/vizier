//! Printed readings of commanders, moves and granted words, each with a near
//! miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000006201", "name":"Node Probe",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// A commander is a designation of a card (rule 903.3): a grant to spells
/// reads it, and so do power and toughness of a group.
#[test]
fn commanders_are_a_described_group() {
    assert!(compiles(
        "Creature — Elemental Wizard",
        "Commander spells you cast have cascade."
    ));
    assert!(compiles(
        "Creature — Elemental",
        "Other commanders you control get +2/+2 and have lifelink."
    ));
    // Only a grant asks with the card at hand.
    assert!(!compiles(
        "Creature — Elemental",
        "Commander spells you cast cost {1} less to cast."
    ));
}

/// "That spell" of a cast trigger states how often it was kicked, which a
/// spell that left the stack still states (rules 608.2h and 702.33e).
#[test]
fn a_cast_trigger_counts_the_kicks_of_its_spell() {
    assert!(compiles(
        "Enchantment",
        "Whenever you cast a kicked spell, you may have this enchantment deal damage to any target equal to the number of times that spell was kicked."
    ));
}

/// Counters that a replaced move to exile states are part of the arrival
/// (rule 122.6), from a change of the move or from an instruction that puts
/// them on the exiled card.
#[test]
fn an_exile_replacement_states_the_counters_of_the_arrival() {
    assert!(compiles(
        "Creature — Dragon",
        "If this creature would die, instead exile it with three egg counters on it."
    ));
    assert!(compiles(
        "Creature — Elf",
        "If a creature an opponent controls would die, instead exile it and put a hit counter on it."
    ));
    // Another instruction is a body, which only a move from the battlefield
    // has.
    assert!(!compiles(
        "Creature — Elf",
        "If a card would be put into an opponent's graveyard from anywhere, instead exile it and you gain 1 life."
    ));
}

/// A spell has the subtypes of instants and sorceries (rule 205.3k), so a
/// static ability describes spells by them.
#[test]
fn a_static_ability_describes_spells_by_a_spell_subtype() {
    assert!(compiles(
        "Creature — Human",
        "Lesson spells you control have lifelink."
    ));
    // A permanent has no such subtype.
    assert!(!compiles(
        "Creature — Human",
        "Lesson creatures you control have lifelink."
    ));
}

/// "The total mana value of all cards revealed this way" sums the cards that
/// the reveal of this resolution showed (rules 202.3 and 701.20a).
#[test]
fn a_trigger_sums_the_mana_value_of_the_cards_that_it_revealed() {
    assert!(compiles(
        "Creature — Beast",
        "When you cast this spell, each player reveals the top card of their library. This creature enters with X +1/+1 counters on it, where X is the total mana value of all cards revealed this way."
    ));
}

/// A spell that exiles itself can arrive with counters of a kind other than
/// time (rule 122.6).
#[test]
fn a_spell_exiles_itself_with_counters_of_another_kind() {
    assert!(compiles(
        "Sorcery",
        "Exile Node Probe with two scream counters on it."
    ));
}
