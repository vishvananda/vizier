//! Conditions of an intervening "if" that name the player of the event.

use super::CompilePath;

fn compile(text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source("Creature — Elf Scout", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// Rules 508.1 and 603.4: "if they aren't attacking you" names the player who
/// declares the attack, so the observer stores that player.
#[test]
fn an_attack_condition_names_the_player_who_attacks() {
    let text = "Whenever a player attacks, if they aren't attacking you, that player chooses an \
                attacking creature. It gets +2/+0 until end of turn.";
    let card = compile(text).unwrap_or_else(|error| panic!("{error}"));
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

/// Rule 603.2c: the history counts the events of a turn of a player, and not
/// their cards, for the kinds of event that it keeps.
#[test]
fn a_first_event_of_a_turn_is_counted_for_the_kinds_that_are_kept() {
    for text in [
        "Whenever you discard one or more cards for the first time each turn, draw that many cards.",
        "Whenever you discard one or more nonland cards for the first time each turn, draw a card.",
        "Whenever one or more land cards are put into your graveyard from anywhere for the first \
         time each turn, draw a card.",
        "Whenever you roll your third die each turn, draw a card.",
    ] {
        compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    for text in [
        "Whenever you discard one or more creature cards for the first time each turn, draw a card.",
        "Whenever one or more creature cards are put into your graveyard from anywhere for the \
         first time each turn, draw a card.",
    ] {
        assert!(compile(text).is_err(), "{text}");
    }
}

/// Rule 601.2c: the cast observer reads the announced targets, for one card
/// type or for any permanent.
#[test]
fn a_spell_that_targets_permanents_offers_them_to_the_body() {
    for text in [
        "Whenever you cast a spell that targets one or more creatures, those creatures gain flying \
         until end of turn.",
        "Whenever you cast a spell that targets one or more creatures, draw a card.",
    ] {
        compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text = "Whenever you cast a spell that targets one or more creatures you control, those \
                creatures gain flying until end of turn.";
    assert!(compile(text).is_err(), "{text}");
}

/// Rule 603.4: "none of them were cast or no mana was spent" is a test of each
/// member that enters. The half that names only the cast is not read.
#[test]
fn an_unpaid_group_entry_is_tested_member_by_member() {
    let head = "Whenever one or more other nontoken creatures you control enter,";
    let text =
        format!("{head} if none of them were cast or no mana was spent to cast them, draw a card.");
    compile(&text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let text = format!("{head} if none of them were cast, draw a card.");
    assert!(compile(&text).is_err(), "{text}");
}

/// Rules 119.3 and 603.2c: an observer of losses of exactly one amount tests
/// each loss. A test of at least an amount is not read.
#[test]
fn a_loss_of_exactly_one_amount_is_tested_for_each_player() {
    let text = "Whenever one or more opponents each lose exactly 1 life, draw a card.";
    compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let text = "Whenever one or more opponents each lose 3 or more life, draw a card.";
    assert!(compile(text).is_err(), "{text}");
}

/// Rule 603.2c: a fight and a block of creatures are two changes, so one line
/// can hold a group of each.
#[test]
fn a_group_of_fights_stands_beside_a_group_of_blocks() {
    for text in [
        "Whenever one or more creatures you control fight or become blocked, draw a card.",
        "Whenever one or more creatures you control become blocked, draw a card.",
    ] {
        compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
