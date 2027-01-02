//! Costs, payments, mana and permissions: each test states an accepted
//! reading and near readings that must still refuse.
use super::context::NodeCapability;
use super::frame::NodeAbility;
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
fn a_mana_ability_reads_the_number_of_counters_it_removes() {
    lowers(
        "Land",
        "{1}, Remove X storage counters from this land: Add X mana in any combination of {W} and/or {U}.",
    );
    lowers(
        "Creature \u{2014} Tyranid",
        "{T}, Remove X +1/+1 counters from this creature: Add X mana of any one color.",
    );
    // Without a tap or a mana cost, a payment could use the source again
    // and again.
    refuses(
        "Land",
        "Remove X storage counters from this land: Add X mana of any one color.",
        NodeCapability::Engine("counted mana beside this activation cost"),
    );
    // The X of the mana cost, or the number of permanents that the cost
    // takes, is the amount too (rule 107.3a).
    lowers(
        "Artifact",
        "{X}, {T}: Add X mana in any combination of colors.",
    );
    lowers(
        "Land",
        "{T}, Sacrifice X Goats: Add X mana of any one color. You gain X life.",
    );
}

#[test]
fn a_mana_ability_creates_a_watcher_of_later_casts() {
    lowers(
        "Artifact",
        "{T}: Add {U}. When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
    );
    // A watcher of another event could miss what the cost of the ability
    // did.
    refuses(
        "Land",
        "{T}: Add {G}. Whenever a creature dies this turn, draw a card.",
        NodeCapability::Engine("created trigger after a state change"),
    );
}

#[test]
fn a_cost_count_over_a_zone_leaves_the_spell_out() {
    lowers(
        "Creature — Avatar",
        "If there are ten or more creature cards total in all graveyards, this spell costs {6} less to cast.",
    );
    lowers(
        "Instant",
        "Delirium — This spell costs {2} less to cast if there are four or more card types among cards in your graveyard.",
    );
    // A printed number of cards in a hand has no filter to leave the spell
    // out of.
    refuses(
        "Instant",
        "This spell costs {2} less to cast if you have no cards in hand.",
        NodeCapability::Engine("count of the hidden cards that a filter describes"),
    );
}

/// How many parameters each cost condition of the text takes: the caster,
/// and the spell only when a scan must leave it out.
fn condition_parameters(type_line: &str, text: &str) -> Vec<usize> {
    audit(type_line, text)
        .iter()
        .filter_map(|audit| match audit.lowered.as_ref() {
            Some(NodeAbility::Group(group)) => Some(&group.parts),
            _ => None,
        })
        .flatten()
        .filter_map(|part| part.condition.as_ref())
        .map(|program| program.parameters.len())
        .collect()
}

#[test]
fn a_scan_that_cannot_count_the_spell_keeps_its_condition() {
    let text = "This spell costs {2} less to cast if there are ten or more instant and sorcery cards in your graveyard.";
    assert_eq!(condition_parameters("Creature \u{2014} Wizard", text), [1]);
    assert_eq!(condition_parameters("Instant", text), [2]);
}

#[test]
fn mana_from_a_source_with_a_quality_is_counted() {
    lowers(
        "Instant",
        "Target creature you control gets +1/+0 until end of turn for each mana from a Treasure that was spent to cast this spell.",
    );
    lowers(
        "Enchantment",
        "When this enchantment enters, create a 1/1 black Bat creature token with flying for each mana from a Cave spent to cast it.",
    );
    // A record of a departure does not keep the tapped state of a source.
    refuses(
        "Instant",
        "Target creature you control gets +1/+0 until end of turn for each mana from a tapped land spent to cast this spell.",
        NodeCapability::Engine("quality of a source of mana"),
    );
}

#[test]
fn an_untap_limit_states_its_permanents_and_players() {
    for text in [
        "You can't untap more than one land during your untap step.",
        "Players can't untap more than one nonbasic land during their untap steps.",
        "As long as this artifact is untapped, players can't untap more than two permanents during their untap steps.",
    ] {
        lowers("Artifact", text);
    }
}

#[test]
fn a_payment_of_life_takes_a_colored_symbol() {
    lowers(
        "Creature \u{2014} Phyrexian",
        "As an additional cost to cast white permanent spells, you may pay 2 life. Those spells cost {W} less to cast if you paid life this way. This effect reduces only the amount of white mana you pay.",
    );
}

#[test]
fn a_later_permission_names_the_cards_that_each_player_exiled() {
    lowers(
        "Sorcery",
        "Each opponent exiles the top two cards of their library. Until end of turn, you may \
         play those cards without paying their mana costs.",
    );
    lowers(
        "Sorcery",
        "Each opponent exiles cards from the top of their library until they have exiled cards \
         with total mana value 5 or greater this way. Until end of turn, you may cast cards \
         exiled this way without paying their mana costs.",
    );
}

#[test]
fn each_player_is_permitted_their_own_part_of_an_exile() {
    lowers(
        "Sorcery",
        "Each player exiles the top card of their library. Until your next end step, each \
         player may play the card they exiled this way.",
    );
}

#[test]
fn a_loop_over_exiled_cards_permits_each_owner() {
    lowers(
        "Instant",
        "Exile target nonland permanent and the top card of your library. For each of those \
         cards, its owner may play it until the end of their next turn.",
    );
}

#[test]
fn a_ban_on_the_hand_stands_beside_the_cards_exiled_this_way() {
    lowers(
        "Artifact",
        "{T}: Each player exiles the top seven cards of their library. Until your next turn, \
         players may play cards they exiled this way, and they can't play cards from their hand.",
    );
}

#[test]
fn a_card_that_a_counter_exiled_is_permitted() {
    lowers(
        "Instant",
        "Counter target spell. If that spell is countered this way, exile it instead of putting it \
         into its owner's graveyard. You may play it without paying its mana cost for as long as \
         it remains exiled.",
    );
}

#[test]
fn a_card_that_died_is_permitted_as_its_adventure() {
    lowers(
        "Creature — Zombie",
        "When this creature dies, you may cast it from your graveyard as an Adventure until the \
         end of your next turn.",
    );
}

#[test]
fn compleated_is_a_declaration_that_the_entry_reads() {
    lowers("Legendary Planeswalker \u{2014} Jace", "Compleated");
}

#[test]
fn a_cast_spell_gains_an_entry_ability() {
    lowers(
        "Artifact",
        "Whenever you cast an artifact creature spell, it gains sunburst.",
    );
    // A card in a graveyard is no spell of a cast trigger.
    refuses(
        "Creature \u{2014} Human",
        "Whenever this creature attacks, target creature card in your graveyard gains bloodthirst 3.",
        NodeCapability::Engine("granted ability on a set that is not of fixed permanents"),
    );
}

#[test]
fn demonstrate_is_a_cast_trigger_of_its_spell() {
    lowers("Sorcery", "Demonstrate\nDestroy target nonland permanent.");
}

#[test]
fn a_cost_puts_a_card_from_hand_on_top_of_the_library() {
    lowers(
        "Artifact",
        "Put a card from your hand on top of your library: Draw a card.",
    );
}

#[test]
fn a_cost_takes_one_object_of_the_announced_mana_value() {
    lowers(
        "Artifact Creature \u{2014} Construct",
        "{T}, Sacrifice an artifact with mana value X: Return target artifact card with mana value less than X from your graveyard to the battlefield.",
    );
    lowers(
        "Enchantment",
        "{X}, Discard a card with mana value X: This enchantment deals X damage to any target.",
    );
    lowers(
        "Artifact",
        "Discard a card with mana value X: Counter target spell with mana value X.",
    );
    // Two objects would have to share one value.
    refuses(
        "Artifact",
        "Discard two cards with mana value X: You gain X life.",
        NodeCapability::Engine("computed bound in a filter that the engine evaluates alone"),
    );
}

#[test]
fn a_stated_x_is_the_only_x_of_an_activation() {
    lowers(
        "Artifact",
        "{X}, {T}: Draw a card. X is the number of cards in your hand.",
    );
    refuses(
        "Artifact",
        "{X}, {T}: Draw a card. X is the number of cards in an opponent's hand.",
        NodeCapability::Engine("a bound on the X of an activation"),
    );
}

#[test]
fn a_player_has_protection_from_a_quality() {
    lowers(
        "Creature",
        "You have protection from each of your opponents.",
    );
    lowers(
        "Enchantment",
        "As this enchantment enters, choose a card name.\nYou have protection from the chosen card name.",
    );
    lowers("Creature", "You have protection from Salamanders.");
    // A temporary effect gives no player a protection from a color.
    refuses(
        "Instant",
        "You gain protection from the color of your choice until end of turn.",
        NodeCapability::Engine("choice that no single entry choice of the face makes"),
    );
}

#[test]
fn an_activation_tax_names_its_generic_mana() {
    lowers(
        "Creature",
        "Loyalty abilities of planeswalkers your opponents control cost {1} more to activate.",
    );
    lowers(
        "Creature",
        "Abilities your opponents activate that target a Merfolk you control cost {2} more to activate.",
    );
    lowers(
        "Creature",
        "Planeswalkers' loyalty abilities you activate cost an additional [+1] to activate.",
    );
}

#[test]
fn a_cumulative_upkeep_action_repeats_for_each_age_counter() {
    lowers(
        "Enchantment",
        "Cumulative upkeep\u{2014}Add {R}. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)",
    );
    lowers(
        "Creature \u{2014} Human Warrior",
        "Cumulative upkeep\u{2014}Have an opponent create a 1/1 red Survivor creature token.",
    );
    // A life change can be impossible (rules 119.7 and 119.8).
    refuses(
        "Snow Creature \u{2014} Wall",
        "Cumulative upkeep\u{2014}An opponent gains 1 life.",
        NodeCapability::Engine("an upkeep action without a test of each repetition"),
    );
}

#[test]
fn a_resolved_effect_states_a_cost_to_attack_or_to_block() {
    lowers(
        "Enchantment",
        "{X}{U}: This turn, creatures can't attack unless their controller pays {X} for each attacking creature they control.",
    );
    lowers(
        "Enchantment",
        "{X}{R}: This turn, creatures can't block unless their controller pays {X} for each blocking creature they control.",
    );
    lowers(
        "Creature \u{2014} Spirit",
        "When this creature enters, until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays {2} for each of those creatures.",
    );
    // Life for each attacking or blocking creature (rules 508.1h and 509.1d).
    lowers(
        "Sorcery",
        "Until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays 2 life for each of those creatures.",
    );
    lowers(
        "Enchantment",
        "Nonblue creatures can't block creatures you control unless their controller pays 1 life for each blocking creature they control.",
    );
    // A cost with colored mana has no unit of a declaration.
    refuses(
        "Sorcery",
        "Until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays {G} for each of those creatures.",
        NodeCapability::Engine("this cost of a declaration for a duration"),
    );
}

#[test]
fn a_mana_ability_counts_the_cards_that_its_player_reveals() {
    lowers(
        "Artifact Creature \u{2014} Construct",
        "{T}: Reveal any number of artifact cards in your hand. Add {C}{C} for each card revealed this way.",
    );
    lowers(
        "Creature \u{2014} Elf Druid",
        "{T}: Reveal any number of creature cards with power 5 or greater from your hand. Add {G} for each card revealed this way.",
    );
    // No kind of revealed card states this filter.
    refuses(
        "Creature \u{2014} Elf Druid",
        "{T}: Reveal any number of creature cards with power 4 or less from your hand. Add {G} for each card revealed this way.",
        NodeCapability::Engine("a counted cost of this object pool"),
    );
}

#[test]
fn each_player_may_play_more_lands() {
    lowers(
        "Enchantment",
        "Each player may play an additional land on each of their turns.",
    );
    lowers(
        "Enchantment",
        "Each player may play two additional lands on each of their turns.",
    );
}

#[test]
fn a_mana_ability_waits_for_priority() {
    lowers(
        "Artifact",
        "Discard your hand, Sacrifice this artifact: Add three mana of any one color. Activate only as an instant.",
    );
}

#[test]
fn a_casting_election_takes_taps_and_discards_beside_mana() {
    lowers(
        "Sorcery",
        "Replicate\u{2014}Tap an untapped Dalek you control. (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)\nDraw a card.",
    );
    lowers(
        "Creature \u{2014} Human",
        "Squad\u{2014}{1}, Discard a card. (As an additional cost to cast this spell, you may pay its squad cost any number of times. When this creature enters, create that many tokens that are copies of it.)",
    );
    // A sacrifice has no form that one election can repeat.
    refuses(
        "Sorcery",
        "Replicate\u{2014}Sacrifice a creature. (When you cast this spell, copy it for each time you paid its replicate cost.)\nDraw a card.",
        NodeCapability::Engine("a keyword cost with parts that its payment does not hold"),
    );
}

#[test]
fn an_opponent_cannot_cause_a_sacrifice_or_a_discard() {
    lowers(
        "Creature \u{2014} Angel",
        "Spells and abilities your opponents control can't cause you to sacrifice permanents.",
    );
    lowers(
        "Legendary Planeswalker \u{2014} Tamiyo",
        "Spells and abilities your opponents control can't cause you to discard cards or sacrifice permanents.",
    );
    // The rule reads only an opponent as the cause.
    refuses(
        "Enchantment",
        "Spells and abilities you control can't cause you to sacrifice permanents.",
        NodeCapability::Engine("no action reads which object causes it"),
    );
}

#[test]
fn a_counted_combat_cost_stands_beside_another_combat_rule() {
    lowers(
        "Artifact Creature \u{2014} Construct",
        "This creature can't block.\nThis creature can't attack unless you pay {1} for each +1/+1 counter on it.",
    );
}

#[test]
fn an_activation_keeps_its_nonzero_x() {
    lowers(
        "Land",
        "{X}{G}: Until end of turn, this land becomes an X/X green Hydra creature. It's still a land. X can't be 0.",
    );
    lowers(
        "Creature \u{2014} Wizard",
        "{2}{B}, Sacrifice X artifacts: Return target creature card with power X or less from your graveyard to the battlefield. X can't be 0.",
    );
}

#[test]
fn a_creature_attacks_only_if_its_controller_sacrifices_a_land() {
    lowers(
        "Creature \u{2014} Dragon",
        "Flying\nThis creature can't attack unless you sacrifice a land. (This cost is paid as attackers are declared.)",
    );
}

#[test]
fn a_creature_attacks_the_player_that_the_effect_names() {
    lowers(
        "Legendary Creature \u{2014} Alien",
        "Whenever Node Probe deals combat damage to a player, until the end of your next turn, target creature attacks that player each combat if able.",
    );
}

#[test]
fn a_requirement_toward_a_chosen_player_stands_beside_another_effect() {
    lowers(
        "Creature \u{2014} Bear Mutant",
        "At the beginning of combat on your turn, mill a card and choose an opponent at random. This creature attacks that player this combat if able. Until end of turn, this creature gains indestructible and gets +1/+1 for each card type among cards in your graveyard.",
    );
}

#[test]
fn each_mode_of_an_activated_ability_reads_the_announced_x() {
    lowers(
        "Legendary Creature \u{2014} Human Cleric",
        "{X}, {T}: Choose one \u{2014}\n\u{2022} Prevent the next X damage that would be dealt to target creature this turn. Spend only white mana on X.\n\u{2022} You gain X life. Spend only white mana on X.",
    );
}

#[test]
fn an_attached_creature_is_unblockable_under_a_condition() {
    lowers(
        "Enchantment \u{2014} Aura",
        "Enchant creature\nAs long as enchanted creature is blue, it gets +1/+1 and can't be blocked.",
    );
    lowers(
        "Legendary Artifact \u{2014} Equipment",
        "During your turn, equipped creature has hexproof and can't be blocked.\nEquip {4} ({4}: Attach to target creature you control. Equip only as a sorcery.)",
    );
}

#[test]
fn a_counted_cost_rule_holds_only_in_the_own_turn() {
    lowers(
        "Creature \u{2014} Orc Ranger",
        "During your turn, spells you cast cost {1} less to cast for each creature you control with power 4 or greater.",
    );
    lowers(
        "Legendary Creature \u{2014} Lemur Bat Ally",
        "Flying\nThe first non-Lemur creature spell with flying you cast during each of your turns costs {1} less to cast.",
    );
}

#[test]
fn a_spell_says_what_produced_the_mana_that_pays_it() {
    lowers(
        "Creature \u{2014} Myr",
        "Spend only mana produced by creatures to cast this spell.",
    );
    lowers(
        "Creature \u{2014} Dinosaur",
        "Spend only mana produced by basic lands to cast this spell.",
    );
    lowers(
        "Legendary Creature \u{2014} Avatar",
        "You can't spend mana to cast this spell.",
    );
    // A producer that no unit of mana notes.
    refuses(
        "Creature \u{2014} Dinosaur",
        "Spend only mana produced by artifacts to cast this spell.",
        NodeCapability::Engine("restriction on the mana that pays a spell"),
    );
}

#[test]
fn a_flashback_cost_counts_the_announced_x() {
    for text in [
        "Draw a card.\nFlashback\u{2014}{R}{R}, Discard X cards.",
        "Draw a card.\nFlashback\u{2014}{R}{R}, Sacrifice X Mountains.",
    ] {
        lowers("Sorcery", text);
    }
}

#[test]
fn the_objects_of_one_activation_cost_are_tested_together() {
    for text in [
        "{1}, {T}, Reveal two cards from your hand that share a color: Draw a card.",
        "Discard two nonland cards with the same name: Draw four cards.",
        "{1}{U}{U}, Discard three cards with different names: Draw five cards.",
        "Tap two untapped creatures you control that share a creature type: Draw a card.",
    ] {
        lowers("Artifact", text);
    }
    // The cost of a cast keeps no relation.
    refuses(
        "Sorcery",
        "As an additional cost to cast this spell, discard two cards with different \
         names.\nDraw a card.",
        NodeCapability::Engine("part that a casting cost cannot take"),
    );
}

#[test]
fn a_cost_can_have_each_other_player_gain_life() {
    lowers(
        "Sorcery",
        "If you control a Forest, rather than pay this spell's mana cost, you may have \
         each other player gain 6 life.\nDestroy all enchantments.",
    );
    // A revealed hand is no part of a payment yet.
    refuses(
        "Sorcery",
        "If you have no land cards in hand, you may reveal your hand rather than pay \
         this spell's mana cost.\nDraw a card.",
        NodeCapability::Engine("a cost part that a player performs"),
    );
}

#[test]
fn a_life_cost_counts_cards_in_hand_or_counters_on_the_source() {
    lowers(
        "Artifact \u{2014} Equipment",
        "Equip\u{2014}Pay 1 life for each card in your hand.",
    );
    lowers(
        "Enchantment",
        "{2}{G}, Pay 3 life for each velocity counter on this enchantment: Destroy target \
         permanent and put a velocity counter on this enchantment. Activate only once each turn.",
    );
}

#[test]
fn a_spell_can_cost_more_when_it_targets_a_quality() {
    lowers(
        "Instant",
        "This spell costs {2} more to cast if it targets a Dragon.\nDestroy target creature.",
    );
    lowers(
        "Instant",
        "This spell costs {3} more to cast if it targets a creature.\nExile target nonland permanent.",
    );
}

#[test]
fn a_player_can_be_kept_from_attacking_you_and_your_permanents() {
    lowers(
        "Sorcery",
        "Until your next turn, target opponent can't attack you or permanents you control.",
    );
}
