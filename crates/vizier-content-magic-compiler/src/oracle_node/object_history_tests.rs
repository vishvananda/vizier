//! Facts about what an object did or suffered in this turn, and tests on the
//! sacrificed object and on the attached permanent.

use super::CompilePath;
use super::tests::probe_source;

/// Every program of the admitted card, or `None` if the card is refused.
fn programs(type_line: &str, text: &str) -> Option<String> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Some(card.abilities.iter().fold(String::new(), |text, ability| {
        text + &format!("{:?}", ability.program)
    }))
}

#[track_caller]
fn assert_reads(type_line: &str, text: &str, expected: &str) {
    let programs = programs(type_line, text).unwrap_or_else(|| panic!("refused: {text}"));
    assert!(programs.contains(expected), "{text}: {programs}");
}

#[track_caller]
fn assert_refused(type_line: &str, text: &str) {
    assert!(programs(type_line, text).is_none(), "{text}");
}

#[test]
fn a_set_reads_one_recorded_fact_of_each_candidate() {
    assert_reads(
        "Artifact",
        "{T}: Put a +1/+1 counter on each creature that entered this turn.",
        "State(EnteredThisTurn)",
    );
    assert_reads(
        "Sorcery",
        "Untap all creatures that attacked this turn.",
        "State(AttackedThisTurn)",
    );
    assert_reads(
        "Sorcery",
        "Destroy all creatures that were dealt damage this turn.",
        "State(WasDealtDamageThisTurn)",
    );
    assert_reads(
        "Sorcery",
        "Return each creature that dealt damage this turn to its owner's hand.",
        "State(DealtDamageThisTurn)",
    );
    assert_reads(
        "Sorcery",
        "Destroy all creatures that dealt damage to you this turn.",
        "DamagedPlayerThisTurn(",
    );
    // The blocker is the actor of a block, the attacker is its object.
    assert_reads(
        "Sorcery",
        "Destroy all creatures that blocked this turn.",
        "ActedWith { act: Blocks, role: Actor",
    );
}

#[test]
fn a_fact_that_no_record_states_is_refused() {
    for text in [
        // No record of the controller as the permanent entered.
        "Destroy all creatures that entered the battlefield under your control this turn.",
        // The record of damage does not say that it was combat damage.
        "Destroy all creatures that dealt combat damage to you this turn.",
    ] {
        assert_refused("Sorcery", text);
    }
}

#[test]
fn the_sacrificed_creature_is_tested_as_it_last_existed() {
    assert_reads(
        "Artifact",
        "{T}, Sacrifice a creature: You gain 1 life. If the sacrificed creature's toughness was 4 or greater, you gain 3 life instead.",
        "SelectMatching",
    );
}

#[test]
fn the_attached_creature_is_tested_where_the_instruction_stands() {
    assert_reads(
        "Artifact — Equipment",
        "At the beginning of your upkeep, put a +1/+1 counter on equipped creature if it's blue.\nEquip {1}",
        "AttachedObject",
    );
    // An earlier effect comes before the read of the host.
    assert_refused(
        "Artifact — Equipment",
        "At the beginning of your upkeep, you gain 1 life. Put a +1/+1 counter on equipped creature if it's blue.\nEquip {1}",
    );
}

#[test]
fn noncombat_damage_tests_the_recipient_on_resolution() {
    assert_reads(
        "Sorcery",
        "Choose target creature or planeswalker. If it was dealt noncombat damage this turn, Node Probe deals 3 damage to it and you gain 3 life. Otherwise, Node Probe deals 1 damage to it and you gain 1 life.",
        "State(WasDealtNoncombatDamageThisTurn)",
    );
}
