//! Printed readings of static abilities and entry changes, each with a near
//! miss.

use super::CompilePath;

fn compiles(type_line: &str, text: &str) -> bool {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005801", "name":"Printed Reading",
        "layout":"normal", "mana_cost":"{4}", "type_line":type_line, "keywords":[],
        "power":"1", "toughness":"1", "oracle_text":text
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    path == CompilePath::Node && result.is_ok()
}

/// Each chapter of a Saga grants for itself (rule 714.2b).
#[test]
fn two_saga_chapters_grant_an_ability() {
    let song = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI, II — Until your next turn, creatures you control gain \"{T}: Add one mana of any color.\"\nIII — Put a +1/+1 counter on each creature you control. Those creatures gain vigilance, trample, and indestructible until end of turn.";
    assert!(compiles("Enchantment — Saga", song));
}

/// "He's a 7/7 Dragon God creature" sets the card type (rule 205.1a).
#[test]
fn a_planeswalker_becomes_only_a_creature() {
    let becomes = "As long as Printed Reading has seven or more loyalty counters on him, he's a 7/7 Dragon God creature with flying and indestructible.";
    assert!(compiles("Legendary Planeswalker — Bahamut", becomes));
    let chosen = becomes.replace(
        "flying and indestructible",
        "flying and protection from the chosen color",
    );
    assert!(!compiles("Legendary Planeswalker — Bahamut", &chosen));
}

/// A chosen type may stay beside the printed ones (rule 205.1b).
#[test]
fn a_chosen_type_is_added() {
    let land = "{T}: Until end of turn, target land you control becomes the basic land type of your choice in addition to its other types.";
    assert!(compiles("Artifact", land));
    let creature = "All Slivers have \"{1}: This permanent becomes the creature type of your choice in addition to its other types until end of turn.\"";
    assert!(compiles("Creature — Illusion Sliver", creature));
}

/// A search and its shuffle keep the depth of the library (rule 701.24b).
#[test]
fn a_found_card_goes_third_from_the_top() {
    let plans =
        "Search your library for a card, then shuffle and put that card third from the top.";
    assert!(compiles("Sorcery", plans));
    let drawn = "Draw a card. Search your library for a card, then shuffle and put that card third from the top.";
    assert!(!compiles("Sorcery", drawn));
}

/// Each counted modifier of one static is a contribution (rule 613.4c).
#[test]
fn two_counted_modifiers_each_contribute() {
    assert!(compiles(
        "Enchantment Creature — Spirit",
        "This creature and enchanted creature each get +1/+1 for each creature you control and +1/+1 for each Aura you control.",
    ));
}

/// Each removed keyword is its own contribution (rule 613.1f).
#[test]
fn two_removed_keywords_compile() {
    assert!(compiles(
        "Enchantment",
        "All creatures lose flying and islandwalk."
    ));
}

/// Three constants state an animation as well as a change by counters. The
/// power 8 names no counter, and the program is still an animation.
#[test]
fn an_animation_is_not_read_as_a_counter_change() {
    let program = crate::compiler_effects::constant_contribution_program(
        vec![8, 8, -1],
        vizier_rules::ContributionKind::Animate,
    );
    assert!(vizier_content_magic::decode_static_operations(&program).is_ok());
}
