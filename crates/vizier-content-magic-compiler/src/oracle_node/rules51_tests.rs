//! Lowering tests for replacement and rules mechanics.

use crate::gather::Gather as _;

use super::tests::audit;

fn refusals(type_line: &str, text: &str) -> Vec<String> {
    audit(type_line, text)
        .iter()
        .flat_map(|row| row.refusals.iter().map(|refusal| format!("{refusal:?}")))
        .gather()
}

#[test]
fn entry_untapped_rules_lower_and_other_changes_still_refuse() {
    for (type_line, text) in [
        ("Enchantment", "Lands you control enter untapped."),
        ("Land", "Gates you control enter untapped."),
        (
            "Enchantment",
            "Creatures your opponents control enter untapped.",
        ),
        (
            "Creature — Turtle",
            "As long as this creature is tapped, other permanents enter tapped.\n\
             As long as this creature is untapped, other permanents enter untapped.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }

    let copy = refusals(
        "Enchantment",
        "Creatures you control enter as a copy of this creature.",
    );
    assert!(
        copy.iter()
            .any(|row| row.contains("no change to another permanent's entry but tapping")),
        "{copy:?}"
    );
}

#[test]
fn granted_split_second_lowers() {
    assert_eq!(
        refusals(
            "Creature — Human Wizard",
            "Instant and sorcery spells you control have split second. (As long as a spell with \
             split second is on the stack, players can't cast spells or activate abilities that \
             aren't mana abilities.)",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn activation_cost_changes_for_loyalty_and_ninjutsu_lower() {
    for (type_line, text) in [
        (
            "Creature — Human",
            "Loyalty abilities of other permanents you control cost {2} less to activate.",
        ),
        (
            "Creature — Rat Ninja",
            "Ninjutsu abilities you activate cost {1} less to activate.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn spell_cost_reductions_for_non_owned_and_shared_subtype_lower() {
    for (type_line, text) in [
        (
            "Legendary Creature — Aetherborn Rogue",
            "Spells you cast but don't own cost {1} less to cast.",
        ),
        (
            "Creature — Illusion",
            "Creature spells you cast that share a creature type with this creature cost {1} less \
             to cast.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn colored_instant_or_sorcery_conspire_grant_lowers() {
    assert_eq!(
        refusals(
            "Legendary Creature — Goblin Shaman",
            "Each red or green instant or sorcery spell you cast has conspire.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn noncreature_from_exile_conspire_grant_lowers() {
    assert_eq!(
        refusals(
            "Legendary Creature — Time Lord Noble",
            "Each noncreature spell you cast from exile has conspire.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn graveyard_to_shuffled_library_replacement_lowers() {
    for (type_line, text) in [
        (
            "Artifact Creature — Golem",
            "Indestructible\nIf Node Probe would be put into a graveyard from anywhere, \
             reveal Node Probe and shuffle it into its owner's library instead.",
        ),
        (
            "Instant",
            "Take an extra turn after this one.\nIf Node Probe would be put into a graveyard from \
             anywhere, reveal Node Probe and shuffle it into its owner's library instead.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn spell_cost_rule_with_cast_by_controller_and_chosen_value_lowers() {
    for (type_line, text) in [
        (
            "Creature — Human Advisor",
            "As this creature enters, choose a noncreature, nonland card name.\n\
             Your opponents can't cast spells with the chosen name.\n\
             Spells with the chosen name you cast cost {2} less to cast.",
        ),
        (
            "Creature — Human Advisor",
            "As this creature enters, choose a color.\n\
             Spells of the chosen color you cast cost {2} less to cast.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn granted_source_departure_and_death_exile_replacements_lower() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Return target creature card with mana value 3 or less from your graveyard to the \
             battlefield. It gains \"If this creature would die, exile it instead.\"",
        ),
        (
            "Creature — Zombie",
            "{1}{B}{B}, {T}: Return target creature card from your graveyard to the battlefield. \
             It gains \"If this creature would leave the battlefield, exile it instead of putting \
             it anywhere else.\" Activate only as a sorcery.",
        ),
        (
            "Artifact",
            "{2}, {T}: Target opponent mills three cards. Put a land card from their graveyard \
             onto the battlefield tapped under your control. It gains \"If this land would leave \
             the battlefield, exile it instead of putting it anywhere else.\"",
        ),
        (
            "Creature — Human",
            "If this permanent would leave the battlefield, exile it instead of putting it \
             anywhere else.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn activation_cost_rule_with_chosen_name_lowers() {
    assert_eq!(
        refusals(
            "Artifact — Vehicle",
            "Flying\nAs this Vehicle enters, choose a nonland card name.\n\
             Activated abilities of sources with the chosen name cost {2} more to activate.\n\
             Crew 2",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn hexproof_family_loss_and_prohibition_lower() {
    assert_eq!(
        refusals(
            "Enchantment Creature — Boar",
            "Creatures you control have hexproof.\n\
             Creatures your opponents control lose hexproof and can't have or gain hexproof.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn emblem_spell_cost_reduction_lowers() {
    assert_eq!(
        refusals(
            "Legendary Planeswalker — Saheeli",
            "+1: Scry 1. Draw a card.\n\
             −2: Create two 1/1 colorless Servo artifact creature tokens. They gain haste until end of turn.\n\
             −4: You get an emblem with \"Artifact creatures you control get +1/+1\" and \"Artifact spells you cast cost {1} less to cast.\"",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn eminence_other_subtype_spell_cost_reduction_lowers() {
    assert_eq!(
        refusals(
            "Legendary Creature — Dragon Avatar",
            "Eminence — As long as Node Probe is in the command zone or on the battlefield, \
             other Dragon spells you cast cost {1} less to cast.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn spell_cost_reduction_for_toughness_greater_than_power_lowers() {
    assert_eq!(
        refusals(
            "Legendary Creature — Treefolk Druid",
            "Each creature spell you cast with toughness greater than its power costs {1} less to cast.",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn targeted_activation_cost_modifiers_lower() {
    for (type_line, text) in [
        (
            "Creature — Phyrexian Warrior",
            "Menace\nEquipment spells you cast cost {1} less to cast.\n\
             Activated abilities of Equipment you control that target this creature cost {1} less to activate.",
        ),
        (
            "Legendary Creature — Merfolk Wizard",
            "Spells your opponents cast that target a Merfolk you control cost {2} more to cast.\n\
             Abilities your opponents activate that target a Merfolk you control cost {2} more to activate.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn draw_limit_per_turn_lowers() {
    for (type_line, text) in [
        (
            "Legendary Planeswalker — Narset",
            "Each opponent can't draw more than one card each turn.",
        ),
        (
            "Enchantment Creature — Spirit",
            "Each player can't draw more than one card each turn.",
        ),
    ] {
        assert_eq!(refusals(type_line, text), Vec::<String>::new(), "{text}");
    }
}
