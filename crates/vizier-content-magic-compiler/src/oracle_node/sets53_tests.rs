//! Tests of the readings of filters, conditions, sets and values that read
//! the object that the source is attached to.

use super::CompilePath;
use super::tests::probe_source;
use crate::OracleGrammarCompiler;

fn compile(type_line: &str, text: &str) -> (CompilePath, Result<(), String>) {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&probe_source(type_line, text), &rules);
    (
        path,
        result.map(drop).map_err(|coverage| format!("{coverage:?}")),
    )
}

fn accepts(type_line: &str, text: &str) {
    let (path, result) = compile(type_line, text);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert_eq!(result, Ok(()), "{text}");
}

fn refuses(type_line: &str, text: &str) {
    let (_, result) = compile(type_line, text);
    assert!(result.is_err(), "accepted {text}");
}

#[test]
fn a_mode_and_a_live_condition_read_the_host_of_the_source() {
    accepts(
        "Artifact — Equipment",
        "Whenever equipped creature deals combat damage, put a charge counter on this Equipment.\nRemove a charge counter from this Equipment: Choose one —\n• Equipped creature gets +2/+2 until end of turn.\n• You gain 2 life.",
    );
    accepts(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature gets -2/-0. It gets -6/-0 instead as long as its controller has seven or more cards in their graveyard.",
    );
    accepts(
        "Enchantment — Aura",
        "Enchant creature\nEnchanted creature doesn't untap during its controller's untap step unless that player is the monarch.",
    );
}

#[test]
fn a_guard_that_reads_the_toughness_of_the_host_stays_refused() {
    // The guard would read what a later layer can change.
    refuses(
        "Artifact — Equipment",
        "As long as equipped creature's toughness is greater than its power, it assigns combat damage equal to its toughness rather than its power.",
    );
}

#[test]
fn a_mandatory_cost_joins_a_modal_spell_and_a_buyback_spell() {
    accepts(
        "Sorcery",
        "As an additional cost to cast this spell, sacrifice a creature.\nChoose one —\n• Draw a card.\n• Destroy target creature.",
    );
    accepts(
        "Sorcery",
        "Buyback {2}\nAs an additional cost to cast this spell, sacrifice a creature.\nDraw a card.",
    );
    refuses(
        "Sorcery",
        "As an additional cost to cast this spell, sacrifice a creature.\nDraw a card.\nBuyback {2}",
    );
}

#[test]
fn a_cost_reduction_can_read_a_target_that_is_a_spell_or_a_card() {
    accepts(
        "Instant",
        "This spell costs {2} less to cast if it targets a blue spell.\nCounter target spell unless its controller pays {3}.",
    );
    accepts(
        "Sorcery",
        "This spell costs {2} less to cast if it targets a creature card with mana value 3 or less.\nReturn target creature card from your graveyard to the battlefield.",
    );
}

#[test]
fn a_shield_reads_the_color_chosen_for_its_source_object() {
    accepts(
        "Enchantment",
        "As this enchantment enters, choose a color.\n{W}: The next time a source of your choice of the chosen color would deal damage to you this turn, prevent that damage.",
    );
}

#[test]
fn a_targeting_rule_can_name_sources_that_opponents_control() {
    accepts(
        "Creature — Insect",
        "This creature can't be the target of abilities from artifact sources your opponents control.",
    );
    accepts(
        "Creature — Troll",
        "This creature can't be the target of nongreen spells your opponents control or abilities from nongreen sources your opponents control.",
    );
    refuses(
        "Creature — Insect",
        "This creature can't be the target of abilities from artifact sources.",
    );
}

#[test]
fn a_casting_branch_keeps_the_receipt_capture_of_each_arm() {
    accepts(
        "Sorcery",
        "Gift a card\nReturn target creature card from your graveyard to the battlefield. Then if the gift was promised and that creature isn't legendary, create a token that's a copy of that creature, except it's 1/1.",
    );
}

#[test]
fn a_block_trigger_can_delay_an_act_on_its_own_source() {
    accepts(
        "Creature — Spider",
        "Whenever this creature blocks a creature with flying, put a +1/+1 counter on this creature at end of combat.",
    );
    accepts(
        "Creature — Spider",
        "Whenever this creature blocks a creature with flying, destroy that creature at end of combat.",
    );
}

#[test]
fn a_mode_can_make_the_opponent_sacrifice() {
    accepts(
        "Instant",
        "Choose one —\n• Target player sacrifices a creature of their choice.\n• Target player sacrifices a planeswalker of their choice.",
    );
    accepts(
        "Sorcery",
        "Choose one —\n• Each opponent sacrifices an artifact of their choice.\n• Each opponent sacrifices an enchantment of their choice.",
    );
}

#[test]
fn an_affinity_for_a_described_permanent_counts_those_you_control() {
    accepts("Creature — Kraken", "Affinity for snow lands");
    accepts("Creature — Construct", "Affinity for artifact creatures");
}

#[test]
fn an_ability_of_a_commander_works_from_the_command_zone() {
    let creature = "Legendary Creature — Vampire Knight";
    for text in [
        "Whenever you cast another Vampire spell, if Node Probe is in the command zone or on \
         the battlefield, create a 1/1 black Vampire creature token.",
        "At the beginning of your upkeep, if Node Probe is in the command zone, you gain 2 life.",
        "{1}{G}{W}{U}: Put Node Probe onto the battlefield from the command zone.",
    ] {
        accepts(creature, text);
    }
    // No read of a card in the command zone observes a gain of life.
    refuses(
        creature,
        "Eminence — Whenever you gain life, if Node Probe is in the command zone or on the \
         battlefield, draw a card.",
    );
}

#[test]
fn a_land_card_can_have_an_adventure_face() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (main, accepted) in [("Land — Town", true), ("Sorcery", false)] {
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f715",
            "name": "Node Probe // Node Errand",
            "layout": "adventure",
            "card_faces": [
                {"name": "Node Probe", "mana_cost": "", "type_line": main,
                 "oracle_text": "{T}: Add {R}."},
                {"name": "Node Errand", "mana_cost": "{R}",
                 "type_line": "Instant — Adventure", "oracle_text": "Draw a card."},
            ],
        }))
        .expect("card source");
        let (_, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(result.is_ok(), accepted, "{main}");
    }
}

#[test]
fn a_joined_rule_keeps_its_own_lines_in_the_display() {
    // The grammar joins two lines into one ability, which leaves the other
    // ability without a range of its own.
    accepts(
        "Creature — Bird Warrior",
        "Flying, vigilance\nCreature tokens you control have flying and vigilance.\n\
         Embalm {4}{W}{U}",
    );
    accepts(
        "Legendary Creature — Elf Warrior",
        "You may look at the top card of your library any time.\n\
         You may cast creature spells from the top of your library.\n\
         {G}, {T}, Tap two untapped creatures you control: Reveal a card from your hand or the \
         top card of your library. If you reveal a creature card this way, put it onto the \
         battlefield. Activate only during your turn.",
    );
}

#[test]
fn an_offering_with_reminder_text_owns_its_keyword() {
    let rules = crate::default_ruleset().unwrap();
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000009401",
        "name": "Generic Patron", "layout": "normal",
        "mana_cost": "{4}{W}{W}", "type_line": "Creature — Spirit",
        "oracle_text": "Fox offering (You may cast this spell any time you could cast an instant by sacrificing a Fox and paying the difference in mana costs between this and the sacrificed Fox. Mana cost includes color.)",
        "power": "5", "toughness": "5", "keywords": ["Offering"]
    })
    .to_string();
    let compiled = crate::compile_json_line(&source, &rules).unwrap();
    assert!(
        compiled.coverage.diagnostics.is_empty(),
        "{:?}",
        compiled.coverage.diagnostics
    );
}

#[test]
fn a_power_and_toughness_value_counts_keywords() {
    accepts(
        "Creature — Angel",
        "This creature gets +1/+1 for each other creature on the battlefield with flying.",
    );
}

#[test]
fn a_permanent_face_takes_its_optional_cost_once() {
    let rules = crate::default_ruleset().unwrap();
    let diagnostics = |type_line: &str, cost: &str| {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009402",
            "name": "Generic Inspector", "layout": "normal",
            "mana_cost": "{2}{G}", "type_line": type_line,
            "oracle_text": format!(
                "As an additional cost to cast this spell, you may {cost}.\nWhen this \
                 creature enters, if its additional cost was paid, you gain 2 life."
            ),
            "power": "2", "toughness": "2", "keywords": []
        })
        .to_string();
        crate::compile_json_line(&source, &rules)
            .map_or_else(|coverage| *coverage, |card| card.coverage)
            .diagnostics
    };
    let paid = diagnostics("Creature — Demon", "sacrifice a creature");
    assert!(paid.is_empty(), "{paid:?}");
    let any_number = diagnostics("Creature — Demon", "sacrifice any number of creatures");
    assert!(!any_number.is_empty(), "a number of payments, not one");
}

#[test]
fn scavenge_reads_a_power_that_the_card_defines() {
    let rules = crate::default_ruleset().unwrap();
    let diagnostics = |text: &str| {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000009403",
            "name": "Node Probe", "layout": "normal",
            "mana_cost": "{3}{B}", "type_line": "Creature — Fungus",
            "oracle_text": format!("{text}\nScavenge {{4}}{{B}}"),
            "power": "*", "toughness": "*", "keywords": ["Scavenge"]
        })
        .to_string();
        crate::compile_json_line(&source, &rules)
            .map_or_else(|coverage| *coverage, |card| card.coverage)
            .diagnostics
    };
    let defined = diagnostics(
        "Node Probe's power and toughness are each equal to the number of other creature \
         cards in your graveyard.",
    );
    assert!(defined.is_empty(), "{defined:?}");
    let undefined = diagnostics("Trample");
    assert!(!undefined.is_empty(), "nothing defines the power");
}

#[test]
fn a_counter_recipient_is_chosen_among_targets_or_returned_cards() {
    accepts(
        "Sorcery",
        "Tap up to two target creatures. Put a stun counter on either of them. Then put a stun \
         counter on either of them.",
    );
    accepts(
        "Sorcery",
        "Return up to two target creature cards with total mana value 3 or less from your \
         graveyard to the battlefield. Put a deathtouch counter on either of them. Then put a \
         menace counter on either of them.",
    );
    refuses(
        "Creature — Human",
        "Whenever this creature deals combat damage to a player, choose a suspended card you own \
         and remove that many time counters from it.",
    );
}

#[test]
fn an_attack_filter_names_the_opponents_of_one_player() {
    accepts(
        "Creature — Dragon",
        "Creatures attacking your opponents and/or planeswalkers they control have double \
         strike.",
    );
    accepts(
        "Creature — Dragon",
        "Creatures attacking one of your opponents have double strike.",
    );
    // An attack on any player is an attack on one of several players.
    refuses(
        "Creature — Dragon",
        "Whenever this creature attacks, each creature you control attacking a player gets \
         +1/+0 until end of turn for each creature that player controls.",
    );
}

#[test]
fn the_greatest_discard_is_read_before_every_hand_is_discarded() {
    let draws = "draws cards equal to the greatest number of cards a player discarded this way.";
    accepts(
        "Sorcery",
        &format!("Each player discards their hand, then {draws}"),
    );
    // Only the discard of every player is read before the loop.
    refuses(
        "Sorcery",
        &format!("Each opponent discards their hand, then {draws}"),
    );
}

/// The draw by the greatest number of cards discarded counts only the hands
/// that the discard can take, so a rule that keeps one lowers beside it.
#[test]
fn an_effect_can_stop_a_discard() {
    accepts(
        "Enchantment",
        "Spells and abilities your opponents control can't cause you to discard cards.",
    );
}

#[test]
fn a_member_of_the_exiled_cards_is_a_target() {
    let returns = "At the beginning of your end step, return target card exiled with Node Probe \
                   to its owner's hand.";
    accepts("Legendary Creature — Beast", returns);
    accepts(
        "Legendary Artifact",
        "{1}, {T}: Put target creature card exiled with Node Probe onto the battlefield tapped \
         under your control.",
    );
}

#[test]
fn a_created_trigger_watches_the_attack_of_one_target() {
    accepts(
        "Creature — Siren",
        "{2}{U}: Goad target creature. Whenever that creature attacks one of your opponents this \
         turn, you draw a card.",
    );
    // The watcher of an attack keeps no object for its body.
    refuses(
        "Creature — Siren",
        "{2}{U}: Goad target creature. Whenever that creature attacks one of your opponents this \
         turn, it gains flying until end of turn.",
    );
}

#[test]
fn a_created_trigger_watches_the_damage_of_each_member_of_a_set() {
    accepts(
        "Enchantment — Saga",
        "I — For each opponent, tap up to one target creature that player controls. Goad those \
         creatures. Until your next turn, whenever any of those creatures deals combat damage \
         to a player, draw a card.",
    );
    // A delayed trigger that fires once is one trigger for the whole set.
    refuses(
        "Artifact",
        "{6}, Exile this artifact: Create a 5/5 blue Dragon Spirit creature token with flying. \
         Return this artifact to the battlefield under its owner's control when that token \
         dies.",
    );
}

#[test]
fn an_offered_cost_compares_with_a_number_that_is_read_at_use() {
    accepts(
        "Enchantment",
        "Once each turn, you may pay {0} rather than pay the mana cost for a spell you cast with \
         mana value X or less, where X is the number of time counters on this enchantment.",
    );
    accepts(
        "Enchantment",
        "You may cast spells with mana value less than or equal to the number of creatures you \
         control from your hand without paying their mana costs.",
    );
}

#[test]
fn a_target_shares_a_type_with_an_earlier_target() {
    accepts(
        "Sorcery",
        "Exchange control of two target permanents that share a permanent type.",
    );
    accepts(
        "Creature — Human",
        "{T}: You may exchange control of target nonland permanent you control and target \
         permanent an opponent controls that shares a card type with it.",
    );
}

#[test]
fn a_target_group_reads_what_an_earlier_group_chose() {
    accepts(
        "Instant",
        "This spell deals 5 damage to target creature. Exile up to one target Equipment \
         attached to that creature. If that creature would die this turn, exile it instead.",
    );
    accepts(
        "Sorcery",
        "Up to two target creatures you control each get +1/+0 until end of turn. They each \
         deal damage equal to their power to another target creature, planeswalker, or battle.",
    );
}

#[test]
fn a_count_of_targets_reads_the_kicks_of_the_source_or_the_attacked_opponents() {
    accepts(
        "Creature — Drake",
        "Multikicker {U}\nWhen this creature enters, up to X target creatures gain flying until \
         end of turn, where X is the number of times this creature was kicked.",
    );
    accepts(
        "Creature — Human",
        "Whenever you attack, put a +1/+1 counter on each of up to X target creatures you \
         control, where X is the number of opponents you attacked this turn.",
    );
}

#[test]
fn a_target_of_the_player_that_a_described_creature_attacks() {
    accepts(
        "Creature — Human",
        "Whenever a creature you control with a +1/+1 counter on it attacks, tap target \
         creature defending player controls.",
    );
    accepts(
        "Enchantment",
        "Whenever a creature you control attacks alone, tap up to one target creature \
         defending player controls.",
    );
}

#[test]
fn an_entry_copy_can_take_an_aura() {
    accepts(
        "Creature — Shapeshifter",
        "You may have this creature enter as a copy of any nonland permanent on the battlefield.",
    );
    accepts(
        "Enchantment",
        "You may have this enchantment enter as a copy of any artifact or enchantment on the \
         battlefield.",
    );
}

#[test]
fn a_damaged_target_that_is_a_creature_takes_the_printed_rider() {
    accepts(
        "Sorcery",
        "Node Probe deals 2 damage to any target. If it's a creature, it can't block this turn.",
    );
}

#[test]
fn every_hand_is_one_selection_and_a_static_library_count_is_not() {
    accepts(
        "Sorcery",
        "Exile all cards from all hands and graveyards. Each player's life total becomes 1.",
    );
    refuses(
        "Creature — Wurm",
        "This creature gets -1/-1 for each creature card in your library.",
    );
}

#[test]
fn a_count_reads_the_permanents_of_targeted_players() {
    accepts(
        "Sorcery",
        "Choose any number of target opponents. Create X 1/1 white Human Soldier creature \
         tokens, where X is the number of creatures those opponents control.",
    );
}

#[test]
fn the_leader_of_a_hand_or_permanent_count_takes_control() {
    accepts(
        "Creature — Ogre",
        "At the beginning of your upkeep, if a player controls more creatures than each other \
         player, the player who controls the most creatures gains control of this creature.",
    );
    accepts(
        "Creature — Ogre",
        "At the beginning of your upkeep, if a player has more cards in hand than each other \
         player, the player who has the most cards in hand gains control of this creature.",
    );
    refuses(
        "Creature — Ogre",
        "At the beginning of your upkeep, the player who has the most cards in hand draws a \
         card.",
    );
}

#[test]
fn an_excepting_protection_names_the_attachments_that_stay() {
    for text in [
        "Enchant creature\nEnchanted creature gets +1/+1 and has protection from enchantments. \
         This effect doesn't remove this Aura.",
        "Enchant creature\nEnchanted creature has protection from each color among permanents \
         you control. This effect doesn't remove this Aura.",
        "Enchant creature\nEnchanted creature gets +2/+2 and has protection from each color. \
         This effect doesn't remove Auras.",
    ] {
        accepts("Enchantment — Aura", text);
    }
    refuses(
        "Enchantment — Aura",
        "Enchant land\nEnchanted land has protection from each color. This effect doesn't \
         remove Auras.",
    );
}

#[test]
fn a_token_takes_a_power_and_another_toughness_as_it_is_created() {
    accepts(
        "Sorcery",
        "Exile target creature card from your graveyard. Create a black Zombie creature token. \
         Its power is equal to that card's power and its toughness is equal to that card's \
         toughness.",
    );
}

#[test]
fn a_cast_trigger_can_count_the_spells_cast_before_that_spell() {
    accepts(
        "Enchantment",
        "Whenever you cast an instant or sorcery spell, copy it for each other instant and sorcery spell you've cast before it this turn. You may choose new targets for the copies.",
    );
    accepts(
        "Artifact",
        "Whenever an instant or sorcery spell is cast during your turn, this artifact deals damage to any target equal to 1 plus the number of instant and sorcery spells cast before that spell this turn.",
    );
    // "You" cast no spell that an opponent casts.
    refuses(
        "Enchantment",
        "Whenever an opponent casts an instant or sorcery spell, copy it for each other instant and sorcery spell you've cast before it this turn. You may choose new targets for the copies.",
    );
}

#[test]
fn another_card_after_a_death_excludes_the_card_that_the_dead_creature_became() {
    accepts(
        "Creature — Bird",
        "Whenever this creature or another creature you control with flying dies, return another target creature card with lesser mana value from your graveyard to the battlefield.",
    );
    // The departed creature is read beside a single target only.
    refuses(
        "Creature — Bird",
        "Whenever a creature you control dies, return up to one other target creature card with lesser toughness from your graveyard to your hand.",
    );
}

#[test]
fn the_controller_of_targets_that_share_one_sacrifices_one_of_them() {
    accepts(
        "Sorcery",
        "Choose two target creatures controlled by the same player. That player sacrifices one of them of their choice.",
    );
    accepts(
        "Sorcery",
        "Choose two target creatures controlled by the same player. Their controller chooses and sacrifices one of them. Return the other to its owner's hand.",
    );
}

#[test]
fn a_creature_is_compared_with_its_base_power() {
    accepts(
        "Creature — Zombie",
        "Whenever a creature you control with power greater than its base power deals combat damage to a player, draw a card.",
    );
    accepts(
        "Creature — Zombie",
        "Whenever a Zombie you control dies, if its power was different from its base power, draw a card.",
    );
}

#[test]
fn a_resolving_instruction_tests_an_odd_mana_value() {
    accepts(
        "Creature — Sphinx",
        "Whenever this creature attacks, reveal the top card of your library. You may cast it without paying its mana cost if its mana value is odd. If you don't cast it, draw a card.",
    );
}

#[test]
fn an_activation_cost_change_can_name_cards_in_your_graveyard() {
    accepts(
        "Artifact",
        "Activated abilities of creature cards in your graveyard cost {1} less to activate.",
    );
    refuses(
        "Enchantment",
        "Players can't cast spells from graveyards or activate abilities of cards in graveyards.",
    );
}

#[test]
fn a_card_from_outside_the_game_can_be_named() {
    accepts(
        "Creature — Angel",
        "When this creature enters, you may reveal a card you own named Node Probe from outside the game and put it into your hand.",
    );
}

#[test]
fn a_search_limit_can_count_the_players_who_pass_a_test() {
    accepts(
        "Creature — Cat Scout",
        "When this creature enters, search your library for up to X Plains cards, where X is the number of players who control more lands than you. Reveal those cards, put them into your hand, then shuffle.",
    );
    accepts(
        "Artifact",
        "{T}, Exile this artifact: Search your library for up to X basic land cards, where X is the number of players who control at least two more lands than you. Put those cards onto the battlefield, then shuffle.",
    );
}

#[test]
fn one_sentence_about_lands_and_spells_takes_one_printed_line() {
    accepts(
        "Enchantment",
        "Skip your draw step.\nYou may play lands and cast spells from the top of your library.\nYou can't play lands or cast spells from your hand.",
    );
    accepts(
        "Enchantment",
        "You can't cast more than one spell each turn.\nYou may play lands and cast spells from your graveyard.\nIf a card would be put into your graveyard from anywhere, exile it instead.",
    );
}

#[test]
fn a_spell_takes_both_costs_of_an_and_or_kicker() {
    accepts(
        "Sorcery",
        "Kicker {2}{R} and/or {3}{U} (You may pay an additional {2}{R} and/or {3}{U} as you cast this spell.)\nNode Probe deals 2 damage to target creature. If this spell was kicked with its {2}{R} kicker, it deals 2 damage to that creature's controller. If this spell was kicked with its {3}{U} kicker, draw a card.",
    );
    // One declaration of the face holds no third cost.
    refuses(
        "Sorcery",
        "Kicker {2}{R} and/or {3}{U}\nFlashback {4}\nNode Probe deals 3 damage to target creature.",
    );
}

#[test]
fn a_sacrifice_of_any_number_joins_a_flashback_cast() {
    accepts(
        "Instant",
        "As an additional cost to cast this spell, sacrifice any number of creatures.\nCreate an X/X blue and black Zombie creature token with menace, where X is the total power of the sacrificed creatures.\nFlashback {3}{U}{B} (You may cast this card from your graveyard for its flashback cost and any additional costs. Then exile it.)",
    );
}

#[test]
fn two_static_sentences_share_one_printed_line() {
    accepts(
        "Creature",
        "Lifelink, hexproof from instants\nAs long as your life total is greater than your starting life total, Node Probe gets +1/+1 and has menace. Node Probe gets an additional +5/+5 as long as your life total is at least 10 greater than your starting life total.",
    );
}

#[test]
fn a_later_slot_of_any_targets_takes_its_part_of_the_damage() {
    accepts(
        "Legendary Creature",
        "Flying\nWhenever Node Probe attacks, it deals 4 damage to any target and 3 damage to each of up to two other targets.",
    );
}

#[test]
fn a_permanent_answers_how_it_was_cast() {
    accepts(
        "Legendary Planeswalker — Venser",
        "Each nontoken creature you control that wasn't cast from your hand enters with two additional +1/+1 counters on it.",
    );
    accepts(
        "Legendary Creature",
        "Node Probe has haste and ward {10} as long as it was cast.",
    );
    accepts(
        "Legendary Creature",
        "Whenever Node Probe or another creature you control enters, if you cast it from anywhere other than your hand, it gets +2/+0 and gains haste until end of turn.",
    );
    // No rule holds the set of the players who cast.
    refuses(
        "Enchantment",
        "Creatures played by your opponents enter tapped.",
    );
}

#[test]
fn a_creature_takes_the_damage_of_its_controller_and_their_permanents() {
    accepts(
        "Creature",
        "All damage that would be dealt to you and other permanents you control is dealt to this creature instead.",
    );
}

#[test]
fn a_count_of_deaths_leaves_out_the_chosen_target() {
    accepts(
        "Instant",
        "Destroy target creature. If another creature died this turn, draw a card.",
    );
}

#[test]
fn a_target_card_in_exile_can_have_an_adventure() {
    accepts(
        "Instant",
        "Put target card you don't own in exile that has an Adventure on the bottom of its owner's library.",
    );
}

#[test]
fn the_permanents_of_each_player_who_passes_a_test_are_destroyed() {
    accepts(
        "Artifact",
        "{X}: Destroy each nonland permanent with mana value X whose controller was dealt combat damage by this artifact this turn.",
    );
}

#[test]
fn a_paragraph_after_a_kicker_paragraph_ends_both_spells() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000005301", "name":"Node Probe",
        "layout":"normal", "mana_cost":"{2}", "type_line":"Sorcery", "keywords":["Kicker"],
        "oracle_text":"Kicker {2} (You may pay an additional {2} as you cast this spell.)\nSearch your library for a basic land card. If this spell was kicked, instead search your library for a basic land card and a Shrine card. Reveal those cards, put them into your hand, then shuffle.\nYou gain 2 life."
    }))
    .unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (_, result) = compiler.compile_with_path(&source, &rules);
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn each_player_of_a_target_group_acts_with_one_number_or_gets_tokens() {
    accepts(
        "Sorcery",
        "Any number of target players each discard a number of cards equal to the greatest mana value among permanents you control.",
    );
    accepts(
        "Sorcery",
        "Any number of target players each create a 2/2 black Zombie creature token.",
    );
    // Setting the life total of each of them is not read for a group.
    refuses(
        "Sorcery",
        "Up to one target player's life total becomes half their starting life total, rounded down.",
    );
}

#[test]
fn a_group_of_target_players_can_be_narrowed_by_a_test() {
    accepts(
        "Enchantment — Aura Curse",
        "Enchant player\nAt the beginning of enchanted player's upkeep, any number of target players other than that player each draw cards equal to the number of Curses attached to that player.",
    );
}

#[test]
fn the_cards_of_this_way_are_those_that_the_move_put_there() {
    accepts(
        "Instant",
        "Exile target creature you control, then return that card to the battlefield under its owner's control. If a Pirate was exiled this way, draw a card.",
    );
    accepts(
        "Sorcery",
        "Destroy all enchantments.\nThreshold — If there are seven or more cards in your graveyard, instead destroy all enchantments, then return all cards in your graveyard destroyed this way to the battlefield.",
    );
}

#[test]
fn the_x_of_a_monstrosity_is_the_amount_of_the_event() {
    accepts(
        "Creature — Hydra",
        "{X}{X}{G}: Monstrosity X. (If this creature isn't monstrous, put X +1/+1 counters on it and it becomes monstrous.)\nWhen this creature becomes monstrous, create X X/X green Hydra creature tokens.",
    );
}

#[test]
fn a_static_modifier_reads_the_counters_of_each_affected_creature() {
    accepts(
        "Creature — Beast",
        "Each creature you control gets +1/+1 for each +1/+1 counter on it.",
    );
    accepts(
        "Creature — Beast",
        "Creatures you don't control get -1/-1 for each slime counter on them.",
    );
}

#[test]
fn a_casting_branch_shares_the_delayed_ability_of_its_arms() {
    accepts(
        "Sorcery",
        "Kicker {5} (You may pay an additional {5} as you cast this spell.)\nCreate a 7/1 red \
         Elemental creature token with trample and haste. Exile it at the beginning of the next \
         end step. If this spell was kicked, that creature gets +7/+0 until end of turn.",
    );
}

#[test]
fn a_spell_can_exile_itself_at_the_end_of_a_grouped_branch() {
    accepts(
        "Instant",
        "If you control a creature, draw a card and exile Node Probe.",
    );
}

#[test]
fn the_one_card_taken_from_a_library_keeps_its_mana_value() {
    accepts(
        "Planeswalker — Sorin",
        "+1: Look at the top card of your library. You may reveal that card and put it into your \
         hand. If you do, you lose life equal to its mana value.",
    );
}

#[test]
fn a_triggered_ability_can_name_each_player_of_a_fixed_pair() {
    accepts(
        "Enchantment",
        "At the beginning of your upkeep, you may have two target players exchange life totals.",
    );
}

#[test]
fn a_granted_ability_keeps_its_own_affected_objects() {
    accepts(
        "Creature — Rat",
        "This creature has \"Creatures you control get +1/+1 for each other Rat you control.\"",
    );
}

#[test]
fn a_moved_card_can_be_tested_for_the_zone_that_it_reached() {
    accepts(
        "Creature — Vampire Rogue",
        "When this creature enters, exile up to one target creature card from a graveyard. If a \
         card is put into exile this way, look at the top three cards of your library, then put one \
         of those cards into your hand and the rest into your graveyard.",
    );
}

/// Like [`accepts`], for a card whose mana cost has an X.
fn accepts_with_x(type_line: &str, text: &str) {
    let rules = crate::default_ruleset().unwrap();
    let mut card = probe_source(type_line, text);
    card.mana_cost = Some("{X}{R}".into());
    let (path, result) = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    assert!(result.is_ok(), "{text}: {result:?}");
}

#[test]
fn a_target_count_scales_the_announced_x() {
    accepts_with_x(
        "Sorcery",
        "Choose one —\n• Target creature gets -X/-X until end of turn. You gain X life.\n• Exile \
         up to twice X target cards from graveyards.",
    );
}

#[test]
fn a_target_count_reads_the_mutations_of_the_source() {
    accepts(
        "Creature — Elemental",
        "Whenever this creature mutates, tap up to X target creatures, where X is the number of \
         times this creature has mutated.",
    );
}

#[test]
fn a_reflexive_ability_counts_its_targets_with_a_die_result() {
    accepts(
        "Sorcery",
        "Roll a six-sided die. When you do, Node Probe deals 1 damage to each of up to X target \
         creatures, where X is the result.",
    );
}

#[test]
fn a_division_takes_x_targets() {
    accepts_with_x(
        "Sorcery",
        "Node Probe deals 8 damage divided as you choose among X target creatures and/or \
         planeswalkers.",
    );
}

#[test]
fn a_body_reads_each_member_of_a_printed_number_of_targets() {
    accepts(
        "Sorcery",
        "Node Probe deals 1 damage to any target, 2 damage to another target, and 3 damage to a \
         third target.",
    );
}

#[test]
fn a_card_of_each_color_takes_a_color_of_its_own() {
    accepts(
        "Sorcery",
        "For each color, return up to one target card of that color from your graveyard to your \
         hand.",
    );
}

#[test]
fn the_controller_of_the_one_spell_of_a_group_pays() {
    accepts_with_x(
        "Instant",
        "Put X +1/+1 counters on target creature you control. Then counter up to one target spell \
         unless its controller pays mana equal to the greatest power among creatures you control.",
    );
}

#[test]
fn a_departed_creature_keeps_what_was_attached_to_it() {
    accepts(
        "Creature — Human Cleric",
        "Whenever a creature dies, if an Aura you controlled was attached to it, draw a card.",
    );
}

#[test]
fn a_shared_mana_value_is_an_equal_mana_value() {
    accepts(
        "Enchantment",
        "Whenever an opponent casts a spell, you may reveal the top card of your library. If you \
         do, counter that spell if it has the same mana value as the revealed card.",
    );
}

#[test]
fn a_timed_block_restriction_can_name_its_creatures() {
    accepts(
        "Creature — Human Bard",
        "{2}{U}: Creatures named Node Probe can't be blocked this turn.",
    );
}

#[test]
fn an_ability_can_take_the_target_that_chance_chooses() {
    accepts(
        "Creature — Goblin Pilot",
        "{T}: This creature deals 2 damage to any target chosen at random.",
    );
    // The targets of a spell are still chosen by its controller.
    refuses(
        "Instant",
        "Destroy target creature an opponent controls chosen at random.",
    );
}

#[test]
fn a_revealed_card_of_the_same_mana_value_is_offered() {
    accepts(
        "Enchantment",
        "Whenever an opponent casts a spell, you may reveal the top card of your library. If you \
         do, you may cast that card without paying its mana cost if the two spells have the same \
         mana value.",
    );
}

#[test]
fn the_controller_of_the_first_target_can_choose_the_second() {
    accepts(
        "Creature — Goblin Assassin",
        "{T}: You choose target creature an opponent controls, and that opponent chooses target \
         creature. Flip a coin. If you win the flip, destroy the creature you chose. If you lose \
         the flip, destroy the creature your opponent chose.",
    );
}

#[test]
fn a_countered_spell_shows_its_power() {
    accepts(
        "Instant",
        "Counter target creature spell. Node Probe deals damage equal to that spell's \
         power to its controller.",
    );
}
