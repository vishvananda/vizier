//! Targets drawn from the cards exiled with the source (rule 607.2a).

use super::tests::{audit, probe_source};
use crate::oracle_node::CompilePath;

fn assert_node(type_line: &str, text: &str) {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{text}: {:?}",
        audit(type_line, text)
    );
    let card = card.unwrap_or_else(|error| panic!("{text}: {error:?}"));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    crate::build_catalog(vec![card], &linked)
        .unwrap_or_else(|error| panic!("catalog {text}: {error:?}"));
}

#[test]
fn targets_can_name_cards_exiled_with_the_source() {
    for (type_line, text) in [
        (
            "Creature",
            "{X}{W}: Put target card with mana value X exiled with this creature into its owner's \
             graveyard. You gain X life.",
        ),
        (
            "Creature",
            "{X}{B}: Put target creature card with mana value X exiled with this creature into \
             its owner's graveyard.",
        ),
        (
            "Legendary Creature",
            "When this creature specializes, target creature card exiled with this creature \
             perpetually loses all abilities and has base power and toughness 1/1.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn any_zone_selects_objects_owned_by_one_player() {
    for (type_line, text) in [
        (
            "Land",
            "{3}: Until end of turn, this land becomes an X/X green Plant creature with reach, \
             where X is the greatest mana value among your commanders. It's still a land.",
        ),
        (
            "Artifact Creature",
            "When this creature enters and whenever another artifact you control with mana value \
             3 or greater enters, all artifact creature cards and Spacecraft cards you own \
             perpetually get +1/+1.",
        ),
        (
            "Creature",
            "When this creature enters, each card you own with {X} in its mana cost perpetually \
             gains \"This spell costs {1} less to cast.\"",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn any_zone_without_one_owner_is_refused() {
    let audits = audit(
        "Legendary Creature",
        "Spells and abilities can't be countered.",
    );
    assert!(
        format!("{audits:?}").contains("cards in every zone"),
        "{audits:?}"
    );
}

#[test]
fn departed_source_is_read_as_a_predicate_input() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature dies, the base power and toughness of each creature that dealt \
             damage to it this turn become 0/2.",
        ),
        (
            "Creature",
            "When this creature dies, you may pay {1}{U}. If you do, for each creature that \
             dealt damage to this creature this turn, destroy that creature unless its controller \
             pays 2 life. A creature destroyed this way can't be regenerated.",
        ),
    ] {
        let audits = audit(type_line, text);
        assert!(
            !format!("{audits:?}").contains("the source as an object in this frame"),
            "{text}: {audits:?}"
        );
    }
    assert_node(
        "Creature",
        "When this creature dies, the base power and toughness of each creature that dealt damage \
         to it this turn become 0/2.",
    );
}

#[test]
fn off_battlefield_card_filters_read_chosen_and_exile_states() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Choose a nonland card name. Target player reveals their hand and discards all cards \
             with that name.",
        ),
        (
            "Artifact",
            "{T}, Sacrifice this artifact: Choose up to seven face-up exiled cards you own. Exile \
             all the cards from your library, then put the chosen cards on top of your library.",
        ),
        (
            "Artifact Creature",
            "As this creature enters, choose a creature type.\n\
             This creature is the chosen type in addition to its other types.\n\
             When this creature enters, other creatures you control of the chosen type and \
             creature cards of that type in your hand perpetually get +1/+1.",
        ),
        (
            "Legendary Creature",
            "Whenever this creature attacks, put a time counter on it for each suspended card you \
             own and each other permanent you control with a time counter on it.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn command_zone_card_sets_lower_for_moves_and_unions() {
    for (type_line, text) in [
        (
            "Land",
            "{T}, Sacrifice this land: Put your commander into your hand from the command zone.",
        ),
        (
            "Artifact",
            "{2}, {T}, Exile this artifact: Put all commanders you own from the command zone and \
             from your graveyard into your hand. Then shuffle your graveyard into your library.",
        ),
        (
            "Artifact",
            "{T}, Put a soul counter on this artifact: Put your commander into your hand from the \
             command zone. Then you lose 3 life for each soul counter on this artifact.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn affected_member_reads_its_own_and_controllers_counters() {
    assert_node(
        "Sorcery",
        "Each opponent gets a poison counter. Then each creature your opponents control gets \
         -1/-1 until end of turn for each poison counter its controller has.",
    );
}

#[test]
fn static_abilities_read_creatures_with_no_abilities_after_layer_six() {
    for (type_line, text) in [
        ("Enchantment", "Creatures with no abilities get +2/+2."),
        (
            "Creature",
            "Creatures you control with no abilities can't be blocked by creatures with abilities.",
        ),
        (
            "Creature",
            "Creatures you control with no abilities get +1/+1.",
        ),
    ] {
        assert_node(type_line, text);
    }
    let refused = format!(
        "{:?}",
        audit("Enchantment", "Creatures with no abilities have flying.")
    );
    assert!(
        refused.contains("static selector that reads a fact which a later layer sets"),
        "{refused}"
    );
}

#[test]
fn static_rules_read_counted_comparison_bounds_after_all_layers() {
    assert_node(
        "Artifact",
        "Creatures with power greater than the number of cards in your hand can't attack.",
    );
    let refused = format!(
        "{:?}",
        audit(
            "Enchantment",
            "Creatures with power greater than the number of cards in your hand have flying.",
        )
    );
    assert!(
        refused.contains("computed bound in a filter that the engine evaluates alone"),
        "{refused}"
    );
}

#[test]
fn static_counts_read_each_affected_creature_for_shared_traits_and_equipment() {
    for (type_line, text) in [
        (
            "Artifact",
            "Each creature gets +1/+1 for each other creature on the battlefield that shares at \
             least one creature type with it.",
        ),
        (
            "Artifact",
            "Each nontoken creature you control gets +1/+1 for each other creature you control \
             with the same name as that creature.",
        ),
        (
            "Creature",
            "Each creature you control gets +2/+0 for each Equipment attached to it.",
        ),
        (
            "Creature",
            "This creature gets +2/+0 for each Equipment attached to it.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn resolving_effects_count_battlefield_objects_relative_to_each_affected_creature() {
    for (type_line, text) in [
        (
            "Instant",
            "Each attacking creature gets +1/+0 until end of turn for each nonbasic land \
             defending player controls.",
        ),
        (
            "Instant",
            "Attacking creatures you control get +1/+0 until end of turn for each other attacking \
             creature.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn damage_prevention_reads_source_identity_and_bound_source_objects() {
    for (type_line, text) in [
        (
            "Creature — Frog",
            "Flash\nWhen this creature enters, prevent all combat damage that other creatures would \
             deal this turn.",
        ),
        (
            "Enchantment",
            "Sacrifice this enchantment: Prevent all combat damage a creature of your choice would \
             deal this turn.",
        ),
    ] {
        assert_node(type_line, text);
    }

    let refused = format!(
        "{:?}",
        audit(
            "Instant",
            "Prevent all combat damage that would be dealt by creatures other than target creature \
             this turn.",
        )
    );
    assert!(
        refused.contains("a stored test that compares with a chosen target"),
        "unexpected refusal: {refused}"
    );
}

#[test]
fn graveyard_from_anywhere_triggers_read_the_source_owner() {
    assert_node(
        "Legendary Creature — Eldrazi",
        "When this creature is put into a graveyard from anywhere, its owner shuffles their \
         graveyard into their library.",
    );
    assert_node(
        "Legendary Creature — Eldrazi",
        "When this creature is put into a graveyard from anywhere, you gain 1 life.",
    );
}

#[test]
fn standing_spell_rules_match_spells_cast_from_your_graveyard() {
    for (type_line, text) in [
        (
            "Creature — Rat Wizard",
            "Threshold — {T}: Spells you cast from your graveyard this turn cost {2} less to \
             cast. Activate only if seven or more cards are in your graveyard.",
        ),
        (
            "Enchantment",
            "Spells you cast from your graveyard cost {2} less to cast.",
        ),
        (
            "Enchantment",
            "Spells you cast from your graveyard have convoke.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn protection_reads_shared_card_types_from_linked_exile() {
    assert_node(
        "Artifact Creature — Golem",
        "Imprint — When this creature enters, you may exile target card from a graveyard.\n\
         This creature has protection from each of the exiled card's card types.",
    );
}

#[test]
fn earlier_sacrificed_reads_a_mandatory_sacrifice_cost_only() {
    assert_node(
        "Sorcery",
        "As an additional cost to cast this spell, sacrifice a nonland permanent.\n\
         Each opponent chooses a permanent they control that shares a card type with the \
         sacrificed permanent and sacrifices it.\n\
         Draw a card.",
    );
    let refused = format!(
        "{:?}",
        audit(
            "Sorcery",
            "As an additional cost to cast this spell, discard a card.\n\
             Each opponent chooses a permanent they control that shares a card type with the \
             sacrificed permanent and sacrifices it.",
        )
    );
    assert!(
        refused.contains("record of an earlier object"),
        "unexpected refusal: {refused}"
    );
}

#[test]
fn static_block_rules_evaluate_counted_comparison_bounds() {
    assert_node(
        "Creature — Kraken",
        "Creatures with power less than the number of Islands you control can't block this \
         creature.",
    );
}

#[test]
fn earlier_revealed_reads_a_single_public_library_reveal() {
    for (type_line, text) in [
        (
            "Enchantment",
            "At the beginning of each opponent's upkeep, that player reveals the top card of \
             their library. If it's a creature card, the player puts the card into their graveyard \
             and this enchantment becomes a copy of that card.",
        ),
        (
            "Creature — Shapeshifter",
            "Flying\nYou may look at the top card of your library any time.\nAt the beginning of \
             each combat, you may reveal the top card of your library. If you reveal a creature \
             card this way, this creature becomes a copy of that card until end of turn, except \
             it has flying.",
        ),
    ] {
        assert_node(type_line, text);
    }
}

#[test]
fn object_test_reads_the_top_card_of_a_graveyard_at_initial_state() {
    assert_node(
        "Creature — Angel Spirit",
        "Flying\n{T}: If the top card of target player's graveyard is a creature card, put that \
         card on top of that player's library.",
    );
    let refused = format!(
        "{:?}",
        audit(
            "Creature — Angel Spirit",
            "Flying\n{T}: Target player mills a card. If the top card of that player's graveyard \
             is a creature card, draw a card.",
        )
    );
    assert!(
        refused.contains("no read of this object test here"),
        "unexpected refusal: {refused}"
    );
}

#[test]
fn reflexive_trigger_reads_the_arrived_object_of_its_receipt() {
    assert_node(
        "Instant",
        "Return target creature card from your graveyard to the battlefield. When you do, it \
         fights up to one target creature you don't control.",
    );
    let refused = format!(
        "{:?}",
        audit(
            "Instant",
            "Return up to two target creature cards from your graveyard to the battlefield. When \
             you do, it fights up to one target creature you don't control.",
        )
    );
    assert!(
        refused.contains("reflexive trigger beside several targets"),
        "unexpected refusal: {refused}"
    );
}

#[test]
fn group_object_condition_reads_a_target_group_after_exchange_control() {
    assert_node(
        "Sorcery",
        "Exchange control of two target creatures controlled by different players. If you \
         control neither creature, draw three cards.",
    );
}
