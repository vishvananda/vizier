//! Spells that compile through node lowering pass engine admission.

use vizier_content_magic_compiler::{OracleGrammarCompiler, default_ruleset};

/// One spell for each operation node lowering emits, alone and in
/// sequences.
const SPELLS: [(&str, &str); 40] = [
    ("Sorcery", "Target player draws two cards and loses 2 life."),
    ("Instant", "Node Probe deals 3 damage to any target."),
    (
        "Instant",
        "Destroy target creature. Its controller gains 3 life.",
    ),
    ("Instant", "Return target creature to its owner's hand."),
    (
        "Instant",
        "Put target creature on the bottom of its owner's library.",
    ),
    ("Instant", "Tap target creature."),
    ("Instant", "Counter target spell."),
    ("Instant", "Put a +1/+1 counter on target creature."),
    ("Sorcery", "Target player gets two poison counters."),
    ("Sorcery", "Target player mills three cards."),
    ("Instant", "Target player mills two cards. Draw a card."),
    ("Sorcery", "Target player discards two cards."),
    ("Sorcery", "Target player discards a card at random."),
    ("Sorcery", "Discard a card."),
    ("Instant", "Add {B}{B}{B}."),
    ("Sorcery", "Create two 1/1 green Saproling creature tokens."),
    (
        "Sorcery",
        "Target player creates a tapped 2/2 black Zombie creature token.",
    ),
    ("Sorcery", "Create a Treasure token."),
    ("Sorcery", "Destroy all artifacts and enchantments."),
    ("Sorcery", "Destroy all creatures you don't control."),
    ("Sorcery", "Destroy all creatures with flying."),
    ("Sorcery", "Exile all creatures."),
    (
        "Sorcery",
        "Return all nonland permanents to their owners' hands.",
    ),
    (
        "Sorcery",
        "Node Probe deals 1 damage to each creature without flying.",
    ),
    (
        "Sorcery",
        "Put a +1/+1 counter on each creature you control.",
    ),
    ("Instant", "Destroy target creature you don't control."),
    ("Instant", "Destroy target nonblack creature."),
    ("Instant", "Exile target tapped creature."),
    ("Sorcery", "Destroy up to two target creatures."),
    (
        "Sorcery",
        "Return two target creatures to their owners' hands.",
    ),
    (
        "Sorcery",
        "Put a +1/+1 counter on each of up to three target creatures.",
    ),
    ("Sorcery", "You gain 2 life for each creature you control."),
    (
        "Sorcery",
        "Target player loses 1 life for each creature they control.",
    ),
    ("Sorcery", "Each player draws two cards."),
    ("Sorcery", "Each opponent loses 2 life."),
    ("Instant", "Target creature gets +2/+2 until end of turn."),
    (
        "Instant",
        "Target creature gets +2/+0 and gains first strike until end of turn.",
    ),
    (
        "Instant",
        "Creatures you control get +1/+1 until end of turn.",
    ),
    (
        "Instant",
        "Choose one —\n• Destroy target creature.\n• Draw a card.",
    ),
    (
        "Instant",
        "Choose one or both —\n• Destroy target artifact.\n• Target player gains 3 life.",
    ),
];

#[test]
fn node_lowered_spells_pass_engine_admission() {
    let ruleset = default_ruleset().expect("ruleset");
    let grammar = OracleGrammarCompiler::shared().expect("grammar");
    let lines = SPELLS
        .iter()
        .enumerate()
        .map(|(index, (type_line, text))| {
            let name = format!("Node Probe {index}");
            let line = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012}", index + 1),
                "name": name,
                "layout": "normal",
                "mana_cost": "{1}",
                "type_line": type_line,
                "oracle_text": text.replace("Node Probe", &name),
                "keywords": [],
            })
            .to_string();
            let compiled = grammar.compile_json_line(&line, &ruleset).expect(text);
            assert!(
                compiled
                    .abilities
                    .iter()
                    .all(|ability| ability.mechanic_id == "oracle.spell"),
                "{text} compiles through node lowering"
            );
            line
        })
        .collect::<Vec<_>>();
    let artifact = super::test_support::oracle_fixture_artifact(&lines.join("\n"));
    crate::CardPack::from_artifact(&artifact).expect("engine admission");
}
