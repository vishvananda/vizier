//! Players that an earlier instruction of the same resolution affected.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn compile(type_line: &str, oracle_text: &str) -> Result<crate::CompiledCard, String> {
    let creature = type_line.contains("Creature");
    let source: CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f056",
        "name": "Flow Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap();
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// "If a player is dealt damage this way" and "a player other than you gains
/// life this way" name the players of one instruction (CR 608.2c).
#[test]
fn an_instruction_names_the_players_that_it_affected() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Flow Probe deals 2 damage to any target. If a player is dealt damage this way, scry 1. (Look at the top card of your library. You may put that card on the bottom.)",
        ),
        (
            "Creature — Elf",
            "At the beginning of your end step, target player gains life equal to the total amount of life lost by your opponents this turn. If a player other than you gains life this way, draw a card.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// "For each opponent dealt damage" counts the players of one damage event
/// (CR 603.2c). Their total damage is still no amount of one player.
#[test]
fn a_damage_trigger_counts_the_damaged_players() {
    let head = "Whenever one or more Pirates you control deal damage to your opponents,";
    let text = format!(
        "{head} you create a Treasure token for each opponent dealt damage. (It's an artifact with \"{{T}}, Sacrifice this token: Add one mana of any color.\")"
    );
    compile("Creature — Siren Pirate", &text).unwrap_or_else(|error| panic!("{error}"));
    let text = format!("{head} you gain that much life.");
    let found = compile("Creature — Siren Pirate", &text).expect_err(&text);
    assert!(found.contains("several damaged players"), "{found}");
}

/// "An opponent was dealt noncombat damage" adds the events of each opponent,
/// as each event has one recipient (CR 120.2).
#[test]
fn noncombat_damage_of_any_opponent_counts() {
    let text = "As long as an opponent was dealt noncombat damage this turn, this creature has flying and haste.";
    compile("Creature — Elf", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "You or a player you're attacking" is some player of either set (CR 603.4).
#[test]
fn a_condition_on_a_union_of_players_reads_each_set() {
    let text = "Whenever you attack, if you or a player you're attacking has the initiative, you create two 1/1 white Soldier creature tokens that are tapped and attacking.";
    compile("Enchantment", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "That player chooses up to two ... then sacrifices the rest": the player of
/// the event is the only chooser (CR 608.2d).
#[test]
fn that_player_alone_chooses_in_a_loop_over_them() {
    let text = "Flying\nAt the beginning of each opponent's end step, that player chooses up to two creatures they control, then sacrifices the rest.";
    compile("Creature — Demon", text).unwrap_or_else(|error| panic!("{error}"));
}

/// A loop over "target player" alone is a choice by that player, and a later
/// number reads the cards of that choice (CR 608.2c).
#[test]
fn a_loop_over_the_target_player_alone_lowers() {
    let text = "Target player discards any number of cards, then draws that many cards.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "That player" after a search is the owner of the zones that it looked
/// through, also when the number reads the cards that left one of them.
#[test]
fn the_owner_of_searched_zones_draws_for_the_exiled_cards() {
    let text = "As an additional cost to cast this spell, you may collect evidence 6.\nDestroy all creatures. If evidence was collected, exile a card from an opponent's graveyard. Then search its owner's graveyard, hand, and library for any number of cards with that name and exile them. That player shuffles, then draws a card for each card exiled from their hand this way.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{error}"));
}

/// "That player" after a clash is the opponent that was chosen for it
/// (CR 701.30b).
#[test]
fn a_later_part_names_the_opponent_of_the_clash() {
    for (type_line, text) in [
        (
            "Enchantment — Aura",
            "Enchant creature\nAt the beginning of your end step, clash with an opponent. If you win, gain control of enchanted creature. Otherwise, that player gains control of enchanted creature. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)",
        ),
        (
            "Instant",
            "Prevent all combat damage that would be dealt this turn. Clash with an opponent. If you win, creatures that player controls don't untap during the player's next untap step. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// A rule of one permanent can name the blockers of a player that the
/// resolution chose (CR 608.2d and 509.1b).
#[test]
fn blockers_of_a_chosen_player_are_a_live_rule() {
    let text = "{1}{B}, {T}: Choose a player with the most life or tied for most life. Target creature can't be blocked by creatures that player controls this turn.";
    compile("Land", text).unwrap_or_else(|error| panic!("{error}"));
}

/// Blockers of particular players stay a live rule, but a bound that is a
/// number of the attacker does not: rule 611.2c reads it at each block.
#[test]
fn a_timed_block_rule_names_players_but_no_number_of_the_attacker() {
    let players = "Whenever you put one or more counters on a creature, until end of turn, that creature can't be blocked by creatures your opponents control.";
    compile("Creature — Elf", players).unwrap_or_else(|error| panic!("{error}"));
    // The power of the blocked attacker itself is a live comparison.
    let own = "Whenever a creature you control with reach attacks, untap it and it can't be blocked by creatures with greater power this combat.";
    compile("Creature — Elf", own).unwrap_or_else(|error| panic!("{error}"));
    let number = "Whenever you put one or more counters on a creature, until end of turn, that creature can't be blocked by creatures with power less than its power.";
    assert!(compile("Creature — Elf", number).is_err());
}

/// Players chosen one after another are named by their order (CR 608.2d).
#[test]
fn later_parts_name_the_players_chosen_one_after_another() {
    let text = "At the beginning of your end step, choose a player. They put two +1/+1 counters on a creature they control. Choose a second player to draw a card. Then choose a third player to create two Treasure tokens.";
    compile("Creature — Cat", text).unwrap_or_else(|error| panic!("{error}"));
}
