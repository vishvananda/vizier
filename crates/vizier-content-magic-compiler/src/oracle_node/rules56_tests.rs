//! Costs, payments and rule changes: each test states an accepted reading and
//! near readings that must still refuse.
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
fn a_payment_sacrifices_the_creature_that_dealt_the_damage() {
    lowers(
        "Artifact \u{2014} Equipment",
        "Whenever equipped creature deals combat damage to a player, you may sacrifice it. If you do, draw cards equal to its power.",
    );
    lowers(
        "Artifact Creature \u{2014} Equipment Ogre",
        "Whenever this creature or equipped creature deals combat damage to a player, you may sacrifice it. If you do, discard your hand, then draw three cards.",
    );
    // A body that does not sacrifice the dealer keeps the observer of the
    // damaged player, which holds no creature.
    refuses(
        "Artifact \u{2014} Equipment",
        "Whenever equipped creature deals combat damage to a player, put a +1/+1 counter on it.",
        NodeCapability::Engine("the object of this event at its observer"),
    );
}

#[test]
fn an_offered_removal_may_leave_the_counter_kind_to_the_payer() {
    lowers(
        "Creature \u{2014} Horror",
        "At the beginning of your end step, you may remove a counter from this creature. When you do, draw a card.",
    );
    // Two counters of unnamed kinds would be two choices, and the second
    // could find nothing after the offer.
    refuses(
        "Creature \u{2014} Horror",
        "At the beginning of your end step, you may remove two counters from this creature. When you do, draw a card.",
        NodeCapability::Engine("choosing which counters to remove"),
    );
}

#[test]
fn an_unread_offer_of_an_exile_until_the_source_leaves_is_a_may() {
    lowers(
        "Creature — Bat",
        "When this creature enters, look at target opponent's hand. You may exile a nonland \
         card from it until this creature leaves the battlefield.",
    );
}

#[test]
fn a_forage_is_a_payment_of_one_of_two_costs() {
    lowers(
        "Creature — Frog",
        "Reach\nWhen this creature enters, you may forage. If you do, draw a card.",
    );
    lowers(
        "Creature — Raccoon",
        "When this creature enters, you may forage. When you do, return target permanent card \
         from your graveyard to your hand.",
    );
}

#[test]
fn a_cumulative_upkeep_discard_is_one_counted_payment() {
    lowers(
        "Creature — Sphinx",
        "Flying\nCumulative upkeep—Discard a card.",
    );
}

#[test]
fn a_recover_cost_of_life_is_offered_by_the_program() {
    lowers(
        "Creature — Human Assassin",
        "Recover—Pay half your life, rounded up.",
    );
}

#[test]
fn a_forage_cost_is_one_activated_ability_for_each_way() {
    lowers(
        "Legendary Creature — Squirrel Warlock",
        "{2}, Forage: Put a +1/+1 counter on each other Squirrel you control.",
    );
    lowers(
        "Creature — Squirrel Ranger",
        "{T}, Forage: Add two mana in any combination of colors.",
    );
}

#[test]
fn a_target_kept_from_opponents_for_the_turn_is_a_live_rule() {
    lowers(
        "Instant",
        "Target creature can't be the target of spells or abilities your opponents control this turn.",
    );
}

#[test]
fn a_timed_rule_keeps_spells_of_named_colors_from_targeting() {
    lowers(
        "Instant",
        "Permanents you control can't be the targets of blue or black spells your opponents control this turn.",
    );
    lowers(
        "Instant",
        "Creatures you control can't be the targets of blue or black spells this turn.",
    );
    // Another quality of the spell than its color has no timed form.
    refuses(
        "Instant",
        "Permanents you control can't be the targets of artifact spells this turn.",
        NodeCapability::Engine("targeting restriction for a duration"),
    );
}

#[test]
fn a_cost_puts_graveyard_cards_on_the_bottom_of_the_library() {
    lowers(
        "Creature \u{2014} Centaur",
        "Threshold \u{2014} Put three cards from your graveyard on the bottom of your library: This creature gets +3/+3 until end of turn. Activate only once each turn and only if there are seven or more cards in your graveyard.",
    );
    lowers(
        "Creature \u{2014} Human Advisor",
        "{2}, Put this card from your graveyard on the bottom of your library: You gain 2 life.",
    );
}

#[test]
fn a_resolution_states_a_damage_life_floor_until_end_of_turn() {
    lowers(
        "Instant",
        "Until end of turn, damage that would reduce your life total to less than 1 reduces it to 1 instead.",
    );
}
