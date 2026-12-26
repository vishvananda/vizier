//! Costs of spells and abilities: each case states the accepted reading and a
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
fn the_payer_fixes_the_number_of_a_cost_as_x() {
    lowers(
        "Sorcery",
        "As an additional cost to cast this spell, sacrifice X lands.\nCreate two X/X red Elemental creature tokens.",
    );
    lowers(
        "Creature \u{2014} Elemental",
        "{1}, Sacrifice X creatures: Draw X cards.",
    );
    lowers("Artifact", "{X}, Pay X life: You gain 1 life.");
    // The activator announces the X of the mana cost also when the effect
    // reads nothing of it (rules 601.2b and 602.2b).
    lowers("Artifact", "{X}: You gain 1 life.");
    // Without an {X} or a counted part, nothing states the X of an effect.
    assert!(
        audit("Artifact", "{1}: Draw X cards.")
            .iter()
            .flat_map(|audit| &audit.refusals)
            .any(|refusal| refusal.form == "Expr::AnnouncedX")
    );
}

#[test]
fn a_cost_takes_every_counter_of_its_source() {
    lowers(
        "Artifact",
        "{T}, Remove all charge counters from this artifact: You gain 1 life.",
    );
    // No card prints this cost without a kind of counter, and the grammar
    // does not read it.
    let card = super::tests::probe_source(
        "Artifact",
        "Remove all counters from this artifact: You gain 1 life.",
    );
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = grammar.compile_with_path(&card, &rules);
    assert!(result.is_err(), "{result:?}");
    refuses(
        "Artifact",
        "{T}, Remove all charge counters from this artifact: Add {C}.",
        NodeCapability::Engine("a cost with a number that the payer fixes in a mana ability"),
    );
}

#[test]
fn one_x_states_one_number_of_a_cost() {
    refuses(
        "Creature \u{2014} Elemental",
        "Sacrifice X creatures, Sacrifice X lands: Draw a card.",
        NodeCapability::Engine("two numbers of one cost that one X cannot state"),
    );
}

#[test]
fn an_optional_cost_of_one_object_is_paid_any_number_of_times() {
    lowers(
        "Instant",
        "As an additional cost to cast this spell, you may sacrifice any number of Spirits.\nTarget creature gets +3/+0 until end of turn. For each Spirit sacrificed this way, that creature gets an additional +3/+0 until end of turn.",
    );
    lowers(
        "Sorcery",
        "As an additional cost to cast this spell, you may tap any number of untapped creatures you control. This spell costs {1} less to cast for each creature tapped this way.\nThis spell deals 10 damage to any target.",
    );
    lowers(
        "Instant",
        "As an additional cost to cast this spell, you may exile any number of white cards from your hand. This spell costs {2} less to cast for each card exiled this way.\nYou gain 3 life.",
    );
    // No color states the pool.
    refuses(
        "Instant",
        "As an additional cost to cast this spell, you may exile any number of creature cards from your hand. This spell costs {2} less to cast for each card exiled this way.\nYou gain 3 life.",
        NodeCapability::Engine("a counted cost of this object pool"),
    );
}

#[test]
fn a_cost_of_half_the_life_is_rounded_up() {
    lowers(
        "Enchantment",
        "Pay half your life, rounded up: You gain 1 life.",
    );
    refuses(
        "Enchantment",
        "Pay half your life, rounded down: You gain 1 life.",
        NodeCapability::Engine("a cost amount that reads the game state"),
    );
}

#[test]
fn a_cost_can_put_an_opponents_exiled_card_into_the_graveyard() {
    lowers(
        "Creature — Eldrazi",
        "{2}, Put a card an opponent owns from exile into that player's graveyard: Draw a card.",
    );
}

#[test]
fn a_reveal_of_x_cards_of_one_color_is_a_counted_cost() {
    lowers(
        "Creature — Human",
        "{1}, Reveal X white cards from your hand, Sacrifice this creature: You gain X life.",
    );
    lowers(
        "Creature — Human",
        "Reveal X creature cards from your hand: You gain X life.",
    );
    refuses(
        "Creature — Human",
        "Reveal X legendary cards from your hand: You gain X life.",
        NodeCapability::Engine("a counted cost of this object pool"),
    );
}

#[test]
fn a_granted_ability_can_unattach_or_sacrifice_its_grantor() {
    lowers(
        "Artifact — Equipment",
        "Equipped creature has \"{T}, Unattach Node Probe: You gain 1 life.\"\nEquip {1}",
    );
    lowers(
        "Artifact — Equipment",
        "Equipped creature has \"{T}, Sacrifice Node Probe: You gain 1 life.\"\nEquip {1}",
    );
}

#[test]
fn an_offering_names_a_permanent_quality() {
    lowers(
        "Legendary Creature — Spirit",
        "Fox offering (You may cast this spell any time you could cast an instant by sacrificing a Fox and paying the difference in mana costs between this and the sacrificed Fox. Mana cost includes color.)",
    );
}

#[test]
fn an_optional_cost_is_one_number_that_the_spell_reads() {
    lowers(
        "Creature \u{2014} Elf Detective",
        "As an additional cost to cast this spell, you may collect evidence 6.\nWhen this creature enters, if evidence was collected, put a +1/+1 counter on target creature and you gain 2 life.",
    );
    lowers(
        "Instant",
        "As an additional cost to cast this spell, you may collect evidence 6.\nTarget creature gets +1/+1 until end of turn. If evidence was collected, it gets +2/+2 until end of turn instead.",
    );
    // No printed cost says what "the additional cost" is.
    let unstated = audit(
        "Creature \u{2014} Demon",
        "When this creature enters, if its additional cost was paid, you gain 2 life.",
    );
    assert!(unstated.iter().any(|audit| audit.lowered.is_none()));
}

#[test]
fn a_morph_cost_reveals_a_card_of_one_color() {
    lowers(
        "Creature \u{2014} Horse",
        "Morph\u{2014}Reveal a green card in your hand.",
    );
}
