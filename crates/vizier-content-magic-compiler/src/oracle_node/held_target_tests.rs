//! A later ability keeps a target of its creator (rule 603.7c).
use crate::{OracleGrammarCompiler, default_ruleset};

fn lowers(line: &str, text: &str) {
    let card = super::tests::probe_source(line, text);
    let rules = default_ruleset().unwrap();
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(
        path,
        super::CompilePath::Node,
        "{:?}",
        super::tests::audit(line, text)
    );
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn a_delayed_attack_trigger_keeps_the_targeted_creature() {
    lowers(
        "Legendary Planeswalker — Jaya",
        "−2: Choose target creature you don't control. Whenever you attack this turn, this planeswalker deals damage equal to the number of attacking creatures to that creature.",
    );
}

#[test]
fn a_target_player_draws_at_the_next_upkeep() {
    lowers(
        "Instant",
        "Target player draws a card at the beginning of the next turn's upkeep.",
    );
}

#[test]
fn the_counter_kinds_of_one_object_are_counted() {
    lowers(
        "Artifact",
        "{3}, {T}: Until end of turn, target creature gains \"Whenever this creature deals combat damage to a player, draw a card for each kind of counter on it\" and it can't be blocked this turn.",
    );
}
