//! Offers to each player of a loop: all answer in turn order, and then those
//! who accepted act (rules 101.4 and 608.2d). Value choices that leave values
//! out (rules 201.3 and 608.2d).

use super::tests::probe_source;
use crate::oracle_node::CompilePath;

fn compile(type_line: &str, text: &str) -> Result<(), String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(())
}

#[test]
fn each_player_may_give_up_a_permanent_or_a_whole_hand() {
    for text in [
        "At the beginning of your end step, each opponent may sacrifice a creature of their choice. Each opponent who doesn't loses 2 life.",
        "When this creature enters, each opponent may investigate. Each opponent who doesn't loses 1 life.",
        "When this creature enters, each player may shuffle their hand and graveyard into their library, then each player who does draws seven cards.",
    ] {
        compile("Creature", text).unwrap();
    }
}

/// Two permanents cannot be chosen in part, and counters on the permanents of
/// every accepting player have no single event yet.
#[test]
fn offers_without_a_whole_step_stay_refused() {
    for text in [
        "At the beginning of your end step, each opponent may sacrifice two creatures of their choice.",
        "When this creature enters, each opponent may put a +1/+1 counter on each creature they control.",
    ] {
        let error = compile("Creature", text).expect_err(text);
        assert!(error.contains("decision inside a player loop"), "{error}");
    }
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
        // The trigger cannot keep a card that no view can show.
        (
            "Instant",
            "Exile all cards from your hand face down. At the beginning of the next end step, return those cards to your hand.",
            "delayed trigger of arrivals in this zone",
        ),
        (
            "Instant",
            "Exile up to two target creatures. At the beginning of the next end step, you may pay {3}. If you don't, return those cards to the battlefield under their owners' control.",
            "delayed trigger body with a decision or payment",
        ),
    ] {
        let error = compile(type_line, text).expect_err(text);
        assert!(error.contains(gap), "{error}");
    }
}
