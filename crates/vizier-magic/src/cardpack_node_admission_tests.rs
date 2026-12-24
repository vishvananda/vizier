//! Printed cards whose node program passed the lowering and was then refused
//! by the pack: one card for each cause.

use super::CardPack;

#[expect(
    clippy::needless_pass_by_value,
    reason = "each caller builds the card for one call"
)]
fn admitted(card: serde_json::Value) {
    let pack = CardPack::from_json_lines(&card.to_string());
    assert!(pack.is_ok(), "{}: {:?}", card["name"], pack.err());
}

fn source(name: &str, mana_cost: &str, type_line: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000fa31",
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": type_line,
        "oracle_text": text,
    })
}

fn creature(
    name: &str,
    mana_cost: &str,
    type_line: &str,
    text: &str,
    keywords: &[&str],
) -> serde_json::Value {
    let mut card = source(name, mana_cost, type_line, text);
    card["power"] = "2".into();
    card["toughness"] = "4".into();
    card["keywords"] = keywords.into();
    card
}

#[test]
fn a_provoke_contribution_is_verified_as_a_continuous_program() {
    admitted(creature(
        "Goblin Grappler",
        "{R}",
        "Creature — Goblin",
        "Provoke (Whenever this creature attacks, you may have target creature defending player controls untap and block it if able.)",
        &["Provoke"],
    ));
}

#[test]
fn a_selection_by_state_can_give_protection() {
    admitted(creature(
        "Vexilus Praetor",
        "{3}{W}",
        "Creature — Custodes Warrior",
        "Flash\nVigilance\nAegis of the Emperor — Commanders you control have protection from everything.",
        &["Vigilance", "Flash"],
    ));
}

#[test]
fn a_declaration_of_blockers_is_one_grouped_event() {
    admitted(source(
        "Tide of War",
        "{4}{R}{R}",
        "Enchantment",
        "Whenever one or more creatures block, flip a coin. If you win the flip, each blocking creature is sacrificed by its controller. If you lose the flip, each blocked creature is sacrificed by its controller.",
    ));
}

#[test]
fn a_copied_cast_keeps_the_spell_and_its_caster() {
    admitted(source(
        "Bonus Round",
        "{1}{R}{R}",
        "Sorcery",
        "Until end of turn, whenever a player casts an instant or sorcery spell, that player copies it and may choose new targets for the copy.",
    ));
}

#[test]
fn an_untap_symbol_stands_beside_a_discard_cost() {
    admitted(creature(
        "Vikya, Scorching Stalwart",
        "{2}{W}",
        "Legendary Creature — Human Warrior",
        "{4}{R}, {Q}, Discard a card: Vikya, Scorching Stalwart deals damage equal to its power to any target. If excess damage was dealt to a creature this way, draw a card. ({Q} is the untap symbol.)",
        &[],
    ));
}

#[test]
fn a_counted_cost_registers_its_card_type() {
    admitted(source(
        "Haunting Misery",
        "{1}{B}{B}",
        "Sorcery",
        "As an additional cost to cast this spell, exile X creature cards from your graveyard.\nHaunting Misery deals X damage to target player or planeswalker.",
    ));
}

#[test]
fn an_army_is_chosen_after_a_card_of_a_revealed_hand() {
    let mut card = source(
        "Toll of the Invasion",
        "{2}{B}",
        "Sorcery",
        "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.\nAmass Zombies 1. (Put a +1/+1 counter on an Army you control. It's also a Zombie. If you don't control an Army, create a 0/0 black Zombie Army creature token first.)",
    );
    card["keywords"] = serde_json::json!(["Amass"]);
    admitted(card);
}
