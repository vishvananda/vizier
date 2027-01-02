//! Schemes (rules 314, 701.32, 701.33 and 904): the abilities that function
//! from the command zone, and the ones that stay refused.

use super::tests::probe_source;

fn compile(layout: &str, type_line: &str, text: &str) -> Result<(), String> {
    let mut source = probe_source(type_line, text);
    source.layout = serde_json::from_value(serde_json::json!(layout)).unwrap();
    source.mana_cost = None;
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler
        .compile(&source, &rules)
        .map_err(|error| format!("{error:?}"))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(())
}

#[test]
fn a_scheme_lowers_its_abilities_to_the_command_zone() {
    for (type_line, text) in [
        (
            "Scheme",
            "When you set this scheme in motion, you draw two cards.",
        ),
        (
            "Ongoing Scheme",
            "Creatures you control get +2/+2 and have trample.\nWhen a creature you control dies, abandon this scheme.",
        ),
    ] {
        compile("scheme", type_line, text).unwrap();
    }
}

/// A rule that only permanents are asked for would be silent on a scheme.
#[test]
fn a_scheme_rule_that_no_command_zone_reader_asks_for_refuses() {
    let text = "{T}: You draw a card.";
    compile("scheme", "Ongoing Scheme", text).expect_err(text);
}

#[test]
fn a_plane_lowers_its_planar_abilities_to_the_command_zone() {
    for text in [
        "When you planeswalk to Node Probe, you draw a card.\nWhenever chaos ensues, you draw a card.",
        "When you planeswalk away from Node Probe, destroy all creatures.\nWhenever chaos ensues, you draw a card.",
        "All creatures have vigilance.\nWhenever chaos ensues, you may planeswalk.",
    ] {
        compile("planar", "Plane — Dominaria", text).expect(text);
    }
}

#[test]
fn a_plane_rule_that_no_command_zone_reader_asks_for_refuses() {
    let text = "{T}: You draw a card.\nWhenever chaos ensues, you draw a card.";
    compile("planar", "Plane — Dominaria", text).expect_err(text);
}

/// Rules 901.7 and 904.8: the cost rules, the player rules and the combat
/// restrictions are collected from the command zone.
#[test]
fn a_plane_states_rules_from_the_command_zone() {
    for text in [
        "Creature spells cost {2} less to cast.",
        "You may play any number of lands on each of your turns.",
        "Players skip their untap steps.",
        "Creatures with power 7 or greater can't attack or block.",
        "No more than one creature can attack each combat.",
        "If a source would deal damage to a permanent or player, it deals double that damage instead.",
        "Players may cast enchantment spells as though they had flash.",
    ] {
        let text = format!("{text}\nWhenever chaos ensues, you draw a card.");
        compile("planar", "Plane — Dominaria", &text).expect(&text);
    }
}

/// Rules 311.4 and 613.1f: the characteristic layers read a grant of an
/// ability from the command zone. The other rules of that body stay refused.
#[test]
fn a_plane_grants_abilities_from_the_command_zone() {
    for text in [
        "All creatures have \"{T}: Add {G}{G}.\"\nWhenever chaos ensues, untap all creatures you control.",
        "Instant and sorcery cards in graveyards have flashback. The flashback cost is equal to the card's mana cost.\nWhenever chaos ensues, you draw a card.",
    ] {
        compile("planar", "Plane — Dominaria", text).expect(text);
    }
}

/// Rules 901.7 and 904.8: the collectors of attacks, activations and combat
/// damage read the command zone.
#[test]
fn a_scheme_watches_attacks_and_mana_from_the_command_zone() {
    for text in [
        "Whenever you attack, you draw a card.",
        "Whenever a player taps a land for mana, this scheme deals 1 damage to that player.",
        "Whenever a creature you control deals combat damage to a player, you draw a card.",
    ] {
        compile("scheme", "Ongoing Scheme", text).expect(text);
    }
}

/// Rules 312.5 and 704.6f: "when you encounter" is the act of turning the
/// phenomenon face up. Only the phenomenon itself names it.
#[test]
fn a_phenomenon_lowers_its_encounter_ability() {
    compile(
        "planar",
        "Phenomenon",
        "When you encounter Node Probe, each player draws four cards.",
    )
    .unwrap();
}

#[test]
fn an_opponent_chooses_between_two_named_instruction_lists() {
    let program = compile(
        "scheme",
        "Scheme",
        "When you set this scheme in motion, target opponent chooses self or others. \
         If that player chooses self, the player sacrifices two lands of their choice. \
         If the player chooses others, each of your other opponents sacrifices a land of their choice.",
    );
    assert!(program.is_ok());
}

/// Rules 901.7 and 904.8: the untap step rule, the revealed top cards and a
/// counted bonus function from the command zone.
#[test]
fn a_plane_states_rules_about_untaps_libraries_and_counted_bonuses() {
    for text in [
        "All permanents untap during each player's untap step.",
        "Players play with the top card of their libraries revealed.\nSpells that share a card type with the top card of a library can't be cast.",
        "Each creature gets +1/+1 for each other creature on the battlefield that shares at least one creature type with it.",
    ] {
        let text = format!("{text}\nWhenever chaos ensues, you draw a card.");
        compile("planar", "Plane — Dominaria", &text).expect(&text);
    }
}
