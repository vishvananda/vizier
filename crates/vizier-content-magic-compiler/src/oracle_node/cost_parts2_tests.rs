//! Costs and mana production: each case states the accepted reading and a
//! near reading that no payment states.
use super::context::NodeCapability;
use super::tests::audit;

fn lowers(type_line: &str, text: &str) {
    let audits = audit(type_line, text);
    assert!(
        audits.iter().all(|audit| audit.lowered.is_some()),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

fn refuses(type_line: &str, text: &str, capability: NodeCapability) {
    let audits = audit(type_line, text);
    assert!(
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.capability == capability),
        "{text}: {:?}",
        audits
            .iter()
            .flat_map(|audit| &audit.refusals)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_payer_names_the_kind_of_each_counter() {
    lowers(
        "Artifact",
        "{T}, Remove a counter from a creature you control: You gain 1 life.",
    );
    lowers(
        "Creature \u{2014} Elemental",
        "{1}, Remove two counters from among creatures you control: Draw a card.",
    );
    lowers(
        "Creature \u{2014} Elemental",
        "{1}, Remove a counter from this creature: Draw a card.",
    );
}

#[test]
fn no_payment_names_counters_inside_a_mana_ability() {
    refuses(
        "Artifact",
        "{T}, Remove a counter from a creature you control: Add {C}.",
        NodeCapability::Engine("a counter removal of a kind the payer chooses in a mana ability"),
    );
    // One choice of permanent gives one counter.
    refuses(
        "Artifact",
        "{T}, Remove two counters from a creature you control: You gain 1 life.",
        NodeCapability::Engine("several counters from one chosen permanent"),
    );
}

#[test]
fn a_mana_ability_offers_the_colors_among_its_permanents() {
    lowers(
        "Legendary Artifact",
        "{T}: Add one mana of any color among legendary creatures and planeswalkers you control.",
    );
    lowers(
        "Legendary Land",
        "{T}: Add one mana of any color among legendary creature cards in your graveyard.",
    );
    // The record of the exiled card is a domain of the offered colors.
    lowers(
        "Artifact",
        "Imprint — When this artifact enters, you may exile a nonartifact, nonland card from your hand.\n{T}: Add one mana of any of the exiled card's colors.",
    );
    // A resolving program asks for a color of all five.
    refuses(
        "Artifact",
        "Imprint — When this artifact enters, you may exile a nonartifact, nonland card from your hand.\nWhen this artifact leaves the battlefield, add one mana of any of the exiled card's colors.",
        NodeCapability::Engine("a mana color among the colors of objects as a program resolves"),
    );
}

#[test]
fn a_resolving_spell_asks_for_one_color_for_each_mana() {
    lowers(
        "Sorcery",
        "Add two mana in any combination of colors.\nDraw a card.",
    );
}

#[test]
fn a_cost_rule_names_the_alternative_or_the_keyword_it_cannot_read() {
    refuses(
        "Artifact",
        "Buyback costs cost {2} less.",
        NodeCapability::Engine("no cost change reads which keyword cost a spell is cast with"),
    );
}

#[test]
fn a_cost_mills_or_exiles_the_top_of_the_library() {
    lowers(
        "Creature \u{2014} Human",
        "{2}, Exile the top card of your library: You gain 1 life.",
    );
    lowers(
        "Creature \u{2014} Beast",
        "{R}, Exile the top ten cards of your library: This creature deals 2 damage to any target.",
    );
    lowers(
        "Creature \u{2014} Skeleton",
        "{2}{B}{G}, Mill four cards: Return this card from your graveyard to the battlefield. Activate only as a sorcery.",
    );
    // The ability moves a library card, so it is no mana ability and uses
    // the stack (rule 605.1a).
    lowers("Creature \u{2014} Human", "{T}, Mill a card: Add {C}.");
}

#[test]
fn spent_mana_gives_a_creature_spell_haste() {
    lowers(
        "Land",
        "{T}: Add {C}. If that mana is spent on a creature spell, it gains haste.",
    );
    lowers(
        "Artifact",
        "{T}: Add {R}. If that mana is spent on a Dragon creature spell, it gains haste until end of turn.",
    );
}

#[test]
fn counted_untaps_pay_beside_the_tap_symbol_of_a_noncreature() {
    lowers(
        "Artifact",
        "{W}{W}, {T}, Untap two tapped creatures you control: Draw a card.",
    );
    refuses(
        "Creature \u{2014} Merfolk",
        "{T}, Untap two tapped creatures you control: Draw a card.",
        NodeCapability::Engine("an untap part that could take the source which {T} taps"),
    );
}
