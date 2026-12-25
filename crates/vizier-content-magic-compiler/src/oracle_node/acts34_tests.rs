//! Offers to each player of a loop: all answer in turn order, and then those
//! who accepted act (rules 101.4 and 608.2d). Value choices that leave values
//! out (rules 201.3 and 608.2d).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<(), String> {
    let mut source = probe_source(type_line, text);
    if text.contains(" X ") {
        source.mana_cost = Some("{X}{B}".to_owned());
    }
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(())
}

#[test]
fn each_player_may_give_up_a_permanent_or_a_whole_hand() {
    for text in [
        "At the beginning of your end step, each opponent may sacrifice a nontoken creature of their choice. Each opponent who doesn't loses 2 life for each instant and sorcery card in your graveyard.",
        "When this creature enters, each opponent may investigate. Each opponent who doesn't loses 1 life. You investigate X times, where X is one plus the number of opponents who investigated this way.",
        "When this creature enters, each player may shuffle their hand and graveyard into their library, then each player who does draws seven cards.",
        "When this creature enters, each opponent may put a +1/+1 counter on each creature they control.",
    ] {
        compile("Creature", text).unwrap();
    }
}

/// One player chooses a card for each of several hands: that choice belongs to
/// no single player of the loop.
#[test]
fn a_choice_for_each_player_of_a_loop_stays_refused() {
    let text = "When this creature enters, each opponent reveals their hand. Choose a nonland card from each of those hands. Those players discard those cards.";
    let error = compile("Creature", text).expect_err(text);
    assert!(error.contains("decision inside a player loop"), "{error}");
}

#[test]
fn a_value_choice_offers_only_what_the_text_admits() {
    for (type_line, text) in [
        (
            "Creature",
            "{T}: Choose a creature card name. Reveal the top four cards of your library and put all of them with that name into your hand. Put the rest into your graveyard.",
        ),
        (
            "Creature",
            "{T}: Choose a creature type other than Wall. Target creature becomes that type until end of turn.",
        ),
    ] {
        compile(type_line, text).unwrap();
    }
    let error = compile(
        "Creature",
        "{T}: Choose a creature type other than Elf. Target creature becomes that type until end of turn.",
    )
    .expect_err("only Wall can be left out");
    assert!(error.contains("leaves out"), "{error}");
}

/// A triggered ability shuffles like any other resolution (rule 701.24a).
#[test]
fn a_triggered_ability_shuffles_a_library() {
    for text in [
        "When this creature enters, look at the top three cards of your library, then put them back in any order. You may shuffle. Draw a card.",
        "When this creature leaves the battlefield, shuffle your library.",
    ] {
        compile("Creature", text).unwrap();
    }
}

/// A resolution that asks nothing is not rebuilt, so a shuffle can have
/// instructions around it. A card that enters can ask a choice, so a program
/// that reaches the battlefield keeps the rule of the staged sequence.
#[test]
fn a_shuffle_stands_beside_other_instructions() {
    for text in [
        "Draw a card, then shuffle your library.",
        "Shuffle all nonland cards from your graveyard into your library. You gain life equal to the number of cards shuffled into your library this way.",
    ] {
        compile("Sorcery", text).unwrap();
    }
    let text = "Target permanent's controller sacrifices it. If the player does, they reveal cards from the top of their library until they reveal a permanent card that shares a card type with the sacrificed permanent, put that card onto the battlefield, then shuffle.";
    let error = compile("Sorcery", text).expect_err(text);
    assert!(error.contains("shuffle within a sequence"), "{error}");
}

/// A searcher looks through the hand of another player and then chooses (rule
/// 701.23a). "All" finds each matching card of a public zone (rule 701.23b).
#[test]
fn a_search_takes_the_zones_of_another_player() {
    for text in [
        "Choose a card name. Search target opponent's graveyard, hand, and library for up to four cards with that name and exile them. Then that player shuffles.",
        "Exile target nonbasic land. Search its controller's graveyard, hand, and library for any number of cards with the same name as that land and exile them. Then that player shuffles.",
    ] {
        compile("Sorcery", text).unwrap();
    }
    compile(
        "Sorcery",
        "Choose a nonland card name. Search target player's graveyard, hand, and library for all cards with that name and exile them. Then that player shuffles.",
    )
    .unwrap();
}

/// A search follows an earlier choice of the same resolution (rule 608.2c).
#[test]
fn a_search_follows_an_earlier_choice() {
    for text in [
        "Search your library for a basic land card and put it onto the battlefield tapped. Search your library and graveyard for a card named Nissa, Nature's Artisan, reveal it, put it into your hand, then shuffle.",
        "Discard any number of cards. Search your library for up to that many basic land cards, reveal them, put them into your hand, then shuffle.",
        "Target opponent reveals their hand. You choose up to X nonland cards from it and exile them. For each card exiled this way, search that player's graveyard, hand, and library for any number of cards with the same name as that card and exile them. Then that player shuffles.",
    ] {
        compile("Sorcery", text).unwrap();
    }
}

/// A choice that moves some of the found cards would leave the others behind.
#[test]
fn a_split_of_found_cards_after_an_earlier_search_stays_refused() {
    let text = "Search your library for up to two basic Forest cards, reveal those cards, and put one onto the battlefield tapped and the rest into your hand. Then shuffle.\nSpell mastery — If there are two or more instant and/or sorcery cards in your graveyard, search your library for up to three basic Forest cards instead of two.";
    compile("Sorcery", text).expect_err(text);
}

/// A mode shares the one linked ability of its modal ability, and a delayed
/// trigger can hold every card that an earlier move put somewhere (rules 603.7
/// and 700.2).
#[test]
fn delayed_triggers_hold_moved_sets_and_stand_in_modes() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature enters, choose one —\n• You gain 3 life.\n• Exile another target creature you own. Return it to the battlefield under your control at the beginning of the next end step.",
        ),
        (
            "Instant",
            "Exile any number of target creatures you control. At the beginning of the next end step, return each of them to the battlefield under its owner's control.",
        ),
        (
            "Sorcery",
            "Return each creature card with mana value 2 or less from your graveyard to the battlefield. Exile those creatures at the beginning of your next upkeep.",
        ),
    ] {
        compile(type_line, text).unwrap();
    }
    for (type_line, text, gap) in [
        // One ability has one linked ability, so two different delayed bodies
        // of its modes have no place.
        (
            "Instant",
            "Choose one —\n• Exile target creature. Return it to the battlefield under its owner's control at the beginning of the next end step.\n• Draw a card at the beginning of the next turn's upkeep.",
            "modes that schedule different abilities",
        ),
        (
            "Sorcery",
            "Draw three cards. Discard three cards at the beginning of the next end step.",
            "delayed trigger body with a decision or payment",
        ),
    ] {
        let error = compile(type_line, text).expect_err(text);
        assert!(error.contains(gap), "{error}");
    }
}

#[test]
fn a_described_aura_token_needs_the_host_of_its_creation() {
    compile(
        "Creature",
        "When this creature enters, create a red Aura enchantment token named Mark of the Rani attached to another target creature. That token has enchant creature and \"Enchanted creature gets +2/+2 and is goaded.\"",
    )
    .unwrap();
    // A player is not yet a host of a created Aura (rule 303.4).
    let error = compile(
        "Creature",
        "When this creature enters, create a legendary black Aura Curse enchantment token named Selenia's Curse attached to target opponent. The token has enchant player and \"If enchanted player would lose life, they lose twice that much life instead.\"",
    )
    .expect_err("an Aura token on a player");
    assert!(error.contains("host of an Aura token"), "{error}");
}

/// "That card" of a discard is the card of the event, which a payment moves
/// from the graveyard and a later permission names in exile (rules 400.7j and
/// 603.10).
#[test]
fn a_payment_moves_the_discarded_card_and_names_it_in_exile() {
    compile(
        "Creature",
        "Whenever you discard a card, you may exile that card from your graveyard. If you do, you may play that card this turn.",
    )
    .unwrap();
    compile(
        "Creature",
        "{U}: Each player reveals the top card of their library. You may put the revealed cards into their owners' graveyards. If you don't, each player draws a card.",
    )
    .unwrap();
    // One trigger for a whole batch of discards keeps none of its cards.
    let error = compile(
        "Creature",
        "Whenever you discard one or more nonland cards, you may exile one of them from your graveyard. If you do, you may cast it this turn.",
    )
    .expect_err("a batch of discarded cards");
    assert!(
        error.contains("a payment that moves these objects"),
        "{error}"
    );
}

#[test]
fn a_resolution_choice_offers_hand_and_graveyard_options_that_are_possible() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Target opponent reveals their hand. You choose a nonland card from it or a card from their graveyard. Exile that card. You lose 1 life.",
        ),
        (
            "Creature",
            "When this creature enters, you may exile an artifact or creature card from your hand or graveyard and put a cage counter on it.",
        ),
    ] {
        compile(type_line, text).expect(text);
    }
}

#[test]
fn the_controller_may_pay_beside_the_player_who_was_hit() {
    for text in [
        "Whenever this creature deals combat damage to a player, you may pay {2}. If you do, search that player's library for a card and exile it, then the player shuffles.",
        "Flying\nWhenever this creature deals combat damage to a player, you may pay {2}{B}. If you do, choose a color, then that player reveals their hand and discards all cards of that color.",
    ] {
        compile("Creature", text).expect(text);
    }
}

#[test]
fn each_player_keeps_one_permanent_of_each_kind() {
    for text in [
        "Each player chooses from among the permanents they control an artifact, a creature, an enchantment, and a land, then sacrifices the rest.",
        "Each player chooses from the lands they control a land of each basic land type, then sacrifices the rest.",
    ] {
        compile("Sorcery", text).expect(text);
    }
    // Each creature of a party fills one role only.
    let party =
        "Each player chooses a party from among creatures they control, then sacrifices the rest.";
    compile("Sorcery", party).expect_err(party);
}

/// A chosen mode is a body of its own, so each player of a set can choose the
/// cards to discard inside it (rules 101.4 and 700.2).
#[test]
fn a_mode_asks_each_player_of_a_set_to_discard() {
    for text in [
        "Choose one —\n• Each player discards two cards.\n• Draw a card.",
        "Choose one —\n• Each opponent discards a card.\n• Draw a card.",
    ] {
        compile("Sorcery", text).unwrap();
    }
    let text = "Choose one —\n• Each opponent discards X cards.\n• Draw a card.";
    let error = compile("Sorcery", text).expect_err("the number is read at resolution");
    assert!(error.contains("several players"), "{error}");
}

/// Several players face a villainous choice one at a time (rule 701.55d), so
/// one loop holds the choice. Other decisions of a loop stay refused.
#[test]
fn each_opponent_faces_a_villainous_choice_in_turn() {
    for text in [
        "When this creature enters, each opponent faces a villainous choice — That player sacrifices a creature of their choice, or you draw a card.",
        "When this creature enters, each opponent who lost 3 or more life this turn faces a villainous choice — You draw a card, or that player discards a card.",
    ] {
        compile("Creature", text).unwrap();
    }
    let text = "When this creature enters, for each opponent, you mill a card, then return that card from your graveyard to your hand unless that player pays 3 life.";
    let error = compile("Creature", text).expect_err(text);
    assert!(error.contains("decision inside a player loop"), "{error}");
}

/// Any number of target players act on their own cards together (rules 101.4
/// and 608.2b).
#[test]
fn a_group_of_target_players_discards_and_loses_graveyards() {
    for text in [
        "When this creature enters, any number of target players each discard a card.",
        "When this creature enters, exile any number of target players' graveyards.",
    ] {
        compile("Creature", text).unwrap();
    }
    let text = "When this creature enters, any number of target players each discard a number of cards equal to the greatest mana value among permanents you control.";
    let error = compile("Creature", text).expect_err("the number is read at resolution");
    assert!(error.contains("group of targets"), "{error}");
}

/// A count of the other objects of the affected kind is one number for all
/// recipients. A count that leaves out some recipients stays refused.
#[test]
fn a_count_of_the_other_members_is_one_number() {
    compile(
        "Creature",
        "All Sliver creatures get +1/+1 for each other Sliver on the battlefield.",
    )
    .unwrap();
    let text =
        "Each creature you control gets +1/+1 for each other legendary creature you control.";
    let error = compile("Enchantment", text).expect_err(text);
    assert!(error.contains("each affected object"), "{error}");
}

/// "That creature" of "up to one target creature" is the set of the targets
/// that are still legal, so a delayed trigger holds that set (rule 603.7c).
#[test]
fn a_delayed_trigger_holds_the_targets_of_a_group() {
    compile(
        "Creature",
        "Whenever you attack, up to one target attacking creature can't be blocked this turn. At the beginning of the next end step, return that creature to its owner's hand. If you do, create a 1/1 white Soldier creature token.",
    )
    .unwrap();
    // The held targets are no decision of the delayed ability.
    let error = compile(
        "Creature",
        "Whenever you attack, up to one target attacking creature can't be blocked this turn. At the beginning of the next end step, return that creature to its owner's hand. If you do, a creature of your choice an opponent controls perpetually gets -1/-0.",
    )
    .expect_err("a choice in a delayed body");
    assert!(
        error.contains("delayed trigger body with a decision or payment"),
        "{error}"
    );
}

/// Each player who accepts chooses one permanent of their own, and one
/// instruction then puts all counters (rules 101.4 and 608.2d).
#[test]
fn each_player_may_put_counters_on_their_own_creature() {
    compile(
        "Creature",
        "At the beginning of your end step, each player may put two +1/+1 counters on a creature they control. Goad each creature that had counters put on it this way.",
    )
    .unwrap();
    compile(
        "Sorcery",
        "Put a +1/+1 counter on each creature you control. Each opponent may put a +1/+1 counter on each creature they control. For each opponent who does, put a +1/+1 counter on each creature you control.",
    )
    .unwrap();
    // A creature of another player is no permanent of the asked player.
    compile(
        "Creature",
        "At the beginning of your end step, each player may put two +1/+1 counters on a creature you control.",
    )
    .expect_err("counters on a creature of the controller");
}

#[test]
fn a_chosen_odd_or_even_quality_tests_each_number() {
    let exile = "Choose odd or even. Exile each creature with mana value of the chosen quality. (Zero is even.)";
    compile("Sorcery", exile).expect("a chosen quality of mana value");
    compile(
        "Sorcery",
        "Choose odd or even. Return each creature with power of the chosen quality to its owner's hand. (Zero is even.)",
    )
    .expect("a chosen quality of power");
    // A printed parity is another predicate, which no owner states yet.
    assert!(compile("Sorcery", "Destroy each creature with odd mana value.").is_err());
}
