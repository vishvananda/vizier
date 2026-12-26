//! Permissions to play cards and keyword costs: each test states an accepted
//! reading and near readings that must still refuse.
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
fn a_player_who_saw_a_face_down_card_is_permitted_to_play_it() {
    lowers(
        "Sorcery",
        "Search target opponent's library for a card and exile it face down. Then that player shuffles. You may play that card for as long as it remains exiled.",
    );
    lowers(
        "Creature \u{2014} Human",
        "At the beginning of your upkeep, exile the top card of your library face down. You may look at and play that card this turn.",
    );
    // No instruction lets the player look (rule 406.3b).
    refuses(
        "Creature \u{2014} Human",
        "At the beginning of your upkeep, exile the top card of your library face down. You may play that card this turn.",
        NodeCapability::Engine("permission for a face down card that its player may not see"),
    );
}

#[test]
fn an_offer_of_nothing_replaces_an_equip_cycling_or_power_up_cost() {
    for text in [
        "You may pay {0} rather than pay the cycling cost of the first card you cycle each turn.",
        "You may pay {0} rather than pay the equip cost of the first equip ability you activate \
         during each of your turns.",
        "As long as you have seven or more cards in hand, you may pay {0} rather than pay \
         cycling costs.",
    ] {
        lowers("Enchantment", text);
    }
    // No offer of a price is read.
    refuses(
        "Enchantment",
        "You may pay {1} rather than pay the cycling cost of the first card you cycle each turn.",
        NodeCapability::Engine("no static offers an alternative to a keyword cost"),
    );
}

#[test]
fn an_effect_happens_as_a_permission_that_a_resolution_gave_is_used() {
    lowers(
        "Enchantment",
        "{2}{R}: Exile the top card of your library. You may play that card this turn. When you \
         play a card this way, Node Probe deals 2 damage to each player.",
    );
    // The effect may read no fact of the played card.
    refuses(
        "Enchantment",
        "{2}{R}: Exile the top card of your library. You may play that card this turn. When you \
         play a card this way, that card's owner loses 2 life.",
        NodeCapability::Engine("the object of this event at its observer"),
    );
}

#[test]
fn a_spell_cast_by_a_granted_permission_costs_more_or_less() {
    lowers(
        "Instant",
        "Exile target nonland permanent. For as long as that card remains exiled, its owner may \
         play it. A spell cast by an opponent this way costs {2} more to cast.",
    );
}

#[test]
fn a_resolution_gives_flash_to_described_spells() {
    lowers(
        "Instant",
        "You may cast creature spells this turn as though they had flash.",
    );
    lowers(
        "Sorcery",
        "Until your next turn, you may cast sorcery spells as though they had flash.",
    );
}

#[test]
fn a_timed_spell_rule_reads_a_counted_reduction() {
    lowers(
        "Creature",
        "{T}: Spells you cast this turn that are black and/or red cost {X} less to cast, where X \
         is the amount of life you lost this turn. Activate only as a sorcery.",
    );
}

#[test]
fn a_static_rule_changes_the_cost_of_a_keyword_cast() {
    lowers(
        "Artifact",
        "Flashback costs you pay cost {2} less.\nFlashback costs your opponents pay cost {2} more.",
    );
    lowers("Creature", "Dash costs you pay cost {2} less.");
    lowers("Artifact", "Buyback costs cost {2} less.");
    lowers("Artifact", "Unlock costs you pay cost {1} less.");
    lowers("Artifact", "Plotting cards from your hand costs {2} less.");
    refuses(
        "Artifact",
        "Foretelling cards from your hand costs {1} less.",
        NodeCapability::Engine("no cost change of this keyword action"),
    );
}

#[test]
fn a_static_rule_gives_spells_replicate() {
    lowers(
        "Creature",
        "Each Sliver spell you cast has replicate. The replicate cost is equal to its mana cost.",
    );
    lowers(
        "Creature",
        "Each instant and sorcery spell you cast has replicate. The replicate cost is equal to its \
         mana cost.",
    );
    lowers(
        "Creature",
        "Artifact spells you cast have replicate {2}{U}.",
    );
    refuses(
        "Creature",
        "Instant and sorcery spells you cast have gravestorm.",
        NodeCapability::Engine("ability given to spells other than conspire"),
    );
}

#[test]
fn a_static_rule_gives_spells_emerge() {
    lowers(
        "Creature",
        "Each creature spell you cast has emerge. The emerge cost is equal to its mana cost.",
    );
}

#[test]
fn a_permission_gives_flash_to_the_spells_it_casts() {
    lowers(
        "Creature",
        "You may cast noncreature spells from the top of your library. If you cast a spell this way, you may cast it as though it had flash.",
    );
}

#[test]
fn the_exiled_cards_with_a_counter_of_one_kind_and_one_side_of_ownership_are_permitted() {
    lowers(
        "Creature \u{2014} Frog",
        "You may play lands and cast spells from among cards you own in exile with croak counters on them.",
    );
    lowers(
        "Creature \u{2014} Goblin",
        "During your turn, you may play cards you don't own with stash counters on them from exile, \
         and mana of any type can be spent to cast those spells.",
    );
}

#[test]
fn a_permission_for_the_one_card_of_an_exiled_remainder_is_one_use() {
    lowers(
        "Sorcery",
        "Look at the top three cards of your library. Put one of them into your hand, put one of \
         them on the bottom of your library, and exile one of them. You may play the exiled card \
         this turn.",
    );
}

#[test]
fn a_land_play_reads_a_filter_of_permanent_types() {
    lowers(
        "Artifact",
        "You may play historic lands and cast historic spells from the top of your library.",
    );
}

/// Rule 315.5: the abilities of a conspiracy function while it is face up in
/// the command zone. An ability that no observer of that zone reads refuses.
#[test]
fn a_conspiracy_has_abilities_of_the_command_zone() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let compiles = |text| {
        let source = super::tests::probe_source("Conspiracy", text);
        grammar.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(compiles(
        "Each creature you control assigns combat damage equal to its toughness rather than its power."
    ));
    assert!(compiles(
        "The first creature spell you cast each turn costs {1} less to cast.\nYou can't cast instant or sorcery spells."
    ));
    // The zone has no observer of an activated ability.
    assert!(!compiles("{T}: Draw a card."));
}

/// Rule 702.106: a hidden agenda names one card, which the other abilities of
/// its card read. Double agenda names two, which no ability reads yet.
#[test]
fn a_hidden_agenda_names_one_card_of_the_command_zone() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let compiles = |text| {
        let source = super::tests::probe_source("Conspiracy", text);
        grammar.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(compiles(
        "Hidden agenda\nCreatures you control with the chosen name have haste."
    ));
    assert!(!compiles(
        "Creatures you control with the chosen name have haste."
    ));
    assert!(!compiles(
        "Double agenda\nCreatures you control with the chosen name have haste."
    ));
}

/// Rules 702.51 and 702.85: "a spell that has convoke" or "with cascade"
/// reads the spell that is cast. A rule can give either to a spell.
#[test]
fn a_cast_trigger_reads_convoke_and_cascade_of_the_spell() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let compiles = |text| {
        let source = super::tests::probe_source("Enchantment", text);
        grammar.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(compiles(
        "Whenever you cast a spell that has convoke, draw a card."
    ));
    assert!(compiles(
        "Whenever you cast a spell with cascade, draw a card."
    ));
}

#[test]
fn an_offer_reads_what_its_terms_say_the_spell_must_be() {
    lowers(
        "Sorcery",
        "You may cast a noncreature spell from your hand without paying its mana cost.",
    );
    lowers(
        "Sorcery",
        "You may cast an instant or sorcery spell from your hand without paying its mana cost.",
    );
    // The offer reads no supertype.
    refuses(
        "Sorcery",
        "You may cast a legendary spell from your hand without paying its mana cost.",
        NodeCapability::Engine("condition on a spell cast during a resolution"),
    );
}

#[test]
fn a_static_rule_gives_spells_demonstrate() {
    lowers("Creature", "Creature spells you cast have demonstrate.");
}

#[test]
fn a_static_rule_gives_spells_ripple() {
    lowers("Artifact", "Spells you cast have ripple 4.");
}

#[test]
fn a_static_rule_gives_each_instant_and_sorcery_spell_rebound() {
    lowers(
        "Artifact",
        "Instant and sorcery spells have rebound. (The spell's controller exiles the spell as it resolves if they cast it from their hand. At the beginning of that player's next upkeep, they may cast that card from exile without paying its mana cost.)",
    );
}

#[test]
fn an_attack_lets_its_controller_look_at_and_play_the_top_card() {
    lowers(
        "Artifact \u{2014} Vehicle",
        "Whenever this Vehicle attacks, create a Treasure token. Until end of turn, you may look at the top card of your library any time, and you may play lands and cast spells from the top of your library.",
    );
}

#[test]
fn a_resolved_rule_gives_the_spells_of_a_turn_cascade() {
    lowers(
        "Creature \u{2014} Ogre Wizard",
        "Whenever this creature deals combat damage to a player, as you cast spells from your hand this turn, they gain cascade. (When you cast the spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)",
    );
}

#[test]
fn a_resolution_gives_one_use_of_a_zone_permission_for_the_turn() {
    for text in [
        "Discard a card: You may cast a creature spell from your graveyard this turn. Activate \
         only once each turn.",
        "{T}, Pay 2 life: Until end of turn, you may cast a creature spell from among cards \
         exiled with this creature.",
        "Whenever Node Probe attacks, until end of turn, you may play a card exiled with Node \
         Probe.",
    ] {
        lowers("Creature \u{2014} Human", text);
    }
    // The receipt of one use does not cover a cast without the mana cost.
    refuses(
        "Creature \u{2014} Human",
        "{T}: Until end of turn, you may cast a creature spell from among cards exiled with \
         this creature without paying its mana cost.",
        NodeCapability::Engine("election to cast without paying the mana cost"),
    );
}

#[test]
fn the_exiled_card_is_the_record_of_the_source() {
    let exile = "When this creature enters, target opponent reveals their hand. You choose a \
                 nonland card from it. Exile that card.";
    lowers(
        "Creature \u{2014} Human",
        &format!(
            "{exile}\nAs long as there are seven or more cards in your graveyard, you may cast \
             the exiled card, and mana of any type can be spent to cast that spell."
        ),
    );
    // A record's permission does not give a cast without the mana cost.
    refuses(
        "Creature \u{2014} Human",
        "Once during each of your turns, you may play a land or cast a spell from among the \
         cards exiled with this creature without paying its mana cost.",
        NodeCapability::Engine("election to cast without paying the mana cost"),
    );
}

#[test]
fn a_spell_or_land_gets_what_the_permission_that_allowed_it_states() {
    lowers(
        "Creature \u{2014} Dragon",
        "You may cast creature spells with power 4 or greater from the top of your library. If \
         you cast a creature spell this way, it gains haste until end of turn.",
    );
    // One use of the permission is a land play or a cast.
    lowers(
        "Creature \u{2014} Angel",
        "Once during each of your turns, you may play a land from your graveyard or cast a \
         permanent spell with mana value 3 or less from your graveyard. If you do, it gains \
         \"When this permanent is put into a graveyard from the battlefield, exile it and you \
         gain 2 life.\"",
    );
    lowers(
        "Creature \u{2014} Doctor",
        "Once during each of your turns, you may play a historic land or cast a historic \
         permanent spell from your graveyard. If you do, it gains \"If this permanent would \
         leave the battlefield, exile it instead of putting it anywhere else.\"",
    );
}

/// The gift of a cast trigger is linked to the permission and stays refused.
#[test]
fn a_permitted_spell_gets_nothing_from_a_cast_trigger() {
    refuses(
        "Creature \u{2014} Elf Knight",
        "You may cast Aura and Equipment spells from the top of your library. When you cast an \
         Equipment spell this way, it gains \"When this Equipment enters, attach it to target \
         creature you control.\"",
        NodeCapability::Engine("ability or other effect that a permitted spell gets"),
    );
}

#[test]
fn the_card_of_a_temporary_exile_can_be_permitted() {
    lowers(
        "Creature \u{2014} Human Pirate",
        "When this creature enters, exile another target creature or artifact until this creature \
         leaves the battlefield. You may cast that card for as long as it remains exiled, and \
         mana of any type can be spent to cast that spell.",
    );
}

#[test]
fn the_controller_chooses_how_the_creatures_of_opponents_block() {
    lowers(
        "Creature \u{2014} Orc Warrior",
        "{3}{R/W}{R/W}: Creatures your opponents control block this turn if able, and you \
         choose how those creatures block.",
    );
    refuses(
        "Instant",
        "You choose which creatures attack this turn.",
        NodeCapability::Engine("no other player makes this decision"),
    );
}

#[test]
fn an_offered_cast_can_cost_a_discarded_card() {
    lowers(
        "Creature \u{2014} Weasel Mercenary",
        "Whenever this creature deals combat damage to a player, exile cards from the top of your \
         library until you exile a nonland card. You may cast that card by discarding a card \
         rather than paying its mana cost.",
    );
}

#[test]
fn an_offered_cast_can_cost_the_suspend_cost() {
    lowers(
        "Legendary Artifact Creature \u{2014} Alien Advisor",
        "{T}: You may cast a spell with suspend from your hand. If you do, pay its suspend cost \
         rather than its mana cost. Activate only as a sorcery.",
    );
}

#[test]
fn an_offered_cast_of_a_copy_can_cost_generic_mana() {
    lowers(
        "Artifact \u{2014} Book",
        "{T}: Exile target instant or sorcery card from a graveyard. Roll a d20. Activate only as \
         a sorcery.\n1\u{2014}9 | Copy that card. You may cast the copy.\n10\u{2014}19 | Copy \
         that card. You may cast the copy by paying {1} rather than paying its mana cost.\n20 | \
         Copy each card exiled with this artifact. You may cast any number of the copies without \
         paying their mana costs.",
    );
}

#[test]
fn exiled_cards_of_the_library_can_gain_a_conditional_permission() {
    lowers(
        "Legendary Planeswalker \u{2014} Lukka",
        "+1: Exile the top three cards of your library. Creature cards exiled this way gain \
         \"You may cast this card from exile as long as you control a Lukka planeswalker.\"",
    );
    lowers(
        "Enchantment",
        "At the beginning of your upkeep, exile the top card of your library. For as long as it \
         remains exiled, it has \"You may cast this card from exile as long as you've cast \
         another spell this turn.\"",
    );
}

#[test]
fn a_resolving_spell_can_be_exiled_to_be_plotted_or_suspended() {
    lowers(
        "Legendary Creature \u{2014} Human Rogue",
        "Whenever you cast a multicolored instant or sorcery spell from your hand, exile that \
         spell instead of putting it into your graveyard as it resolves. If you do, it becomes \
         plotted. (You may cast it as a sorcery on a later turn without paying its mana cost.)",
    );
    lowers(
        "Legendary Creature \u{2014} Avatar Wizard",
        "Whenever you cast an instant or sorcery spell from your hand during an opponent's turn, \
         exile that card with three time counters on it instead of putting it into your \
         graveyard as it resolves. Then if the exiled card doesn't have suspend, it gains \
         suspend. (At the beginning of your upkeep, remove a time counter. When the last is \
         removed, you may play it without paying its mana cost.)",
    );
}

#[test]
fn a_static_can_give_the_blocks_to_the_attacking_player() {
    lowers(
        "Enchantment",
        "All creatures block each combat if able.\nThe attacking player chooses how each \
         creature blocks each combat.",
    );
}
