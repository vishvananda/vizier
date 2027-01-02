//! Dice, sequences, added phases, copies, tokens and batches.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f057",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// A roll of several dice of at most six sides counts each face (CR 706.2).
#[test]
fn a_count_of_the_dice_that_show_a_face() {
    let text = "{T}: Roll X six-sided dice, where X is the number of Bobbleheads you control. Create a tapped Treasure token for each even result. If you rolled 6 exactly seven times, you win the game.";
    compile("Artifact", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let larger = text.replace("six-sided", "twenty-sided");
    assert!(compile("Artifact", &larger).is_err(), "{larger}");
}

/// "That card" after a reveal of one card or a walk to one card names that
/// card (CR 608.2h).
#[test]
fn a_number_of_the_one_revealed_card() {
    for (type_line, text) in [
        (
            "Creature — Treefolk",
            "Indestructible\nWhenever this creature attacks, reveal the top card of your library. If it's a creature card, you gain life equal to that card's toughness, lose life equal to its power, then put it into your hand.",
        ),
        (
            "Creature — Elemental",
            "At the beginning of your upkeep, reveal cards from the top of your library until you reveal a creature card. Until your next turn, this creature's base power becomes twice that card's power and its base toughness becomes twice that card's toughness. Put the revealed cards on the bottom of your library in a random order.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "That creature" after the instruction that took it answers with what it
/// last was (CR 608.2h). After a sacrifice by each player it is no one
/// permanent.
#[test]
fn the_creature_that_an_instruction_took() {
    for (type_line, text) in [
        (
            "Instant",
            "Destroy target creature. If a white creature dies this way, Flow Probe deals damage to that creature's controller equal to the creature's power.",
        ),
        (
            "Creature — Human",
            "Haste\nWhen this creature enters, exile target creature an opponent controls with greater power. Legendary creatures you control gain protection from each of that creature's colors until end of turn.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    // One permanent of your own sacrifice can be told from the others.
    let own = "Each player sacrifices a creature or planeswalker of their choice. If you sacrificed a permanent this way, you may return another permanent card from your graveyard to your hand.";
    compile("Sorcery", own).unwrap_or_else(|error| panic!("{own}: {error}"));
    let text = "Each player sacrifices a creature of their choice. You draw cards equal to that creature's power.";
    assert!(compile("Sorcery", text).is_err(), "{text}");
}

/// Dice of which only the highest counts are one roll with one result
/// (CR 706.6).
#[test]
fn a_roll_that_keeps_the_highest_die_has_one_result() {
    let text = "Cast this spell only before combat or during combat before blockers are declared.\nRoll two d20 and ignore the lower roll.\n1\u{2014}14 | Choose any number of creatures. They block this turn if able.\n15\u{2014}20 | You choose which creatures block this turn and how those creatures block.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// "If an opponent protects it" reads the protector of the one battle (CR
/// 310.9).
#[test]
fn a_battle_that_an_opponent_protects() {
    let text = "{T}: Choose target battle. If an opponent protects it, remove a defense counter from it. Otherwise, put a defense counter on it. Activate only as a sorcery.";
    compile("Creature — Human", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}
