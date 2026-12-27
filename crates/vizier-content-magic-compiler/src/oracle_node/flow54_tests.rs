//! Single operations of a resolution.
use crate::{CardSource, OracleGrammarCompiler, default_ruleset};

fn source(type_line: &str, oracle_text: &str) -> CardSource {
    let creature = type_line.contains("Creature");
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000f054",
        "name": "Node Probe", "layout": "normal", "mana_cost": "{1}",
        "type_line": type_line, "oracle_text": oracle_text, "keywords": [],
        "power": creature.then_some("1"), "toughness": creature.then_some("1")
    }))
    .unwrap()
}

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let rules = default_ruleset().unwrap();
    OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source(type_line, text), &rules)
        .map_err(|coverage| format!("{coverage:?}"))
}

/// The actor chooses the host of an attachment as the ability resolves (CR
/// 608.2d). A host chosen for each attachment is still refused.
#[test]
fn a_host_is_chosen_from_a_set() {
    for text in [
        "When this creature enters, create a 1/1 white Kor Soldier creature token. You may attach an Equipment you control to it.",
        "When this creature enters, attach all Auras enchanting target permanent to another permanent with the same controller.",
    ] {
        compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text =
        "For each Aura and Equipment you control, you may attach it to a creature you control.";
    let found = compile("Instant", text).expect_err(text);
    assert!(found.contains("choice of the attachment host"), "{found}");
}

/// Each recipient gets the number that is read from it (CR 122.6). A choice
/// of up to that many is still refused.
#[test]
fn each_recipient_gets_its_own_number_of_counters() {
    let text = "When this creature enters, for each creature you control with power greater than that creature's base power, put a number of +1/+1 counters on that creature equal to the difference.";
    compile("Creature — Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// The cards of a search that stay out of the shuffle stay where they are
/// (CR 701.24c). A search of a second zone is still refused.
#[test]
fn a_shuffle_leaves_found_cards_out() {
    for (type_line, text) in [
        (
            "Creature — Bear",
            "{1}{B}: Target player searches their library for a card, then shuffles and puts that card on top.",
        ),
        (
            "Sorcery",
            "Search your library for up to four creature cards with different powers and reveal them. An opponent chooses two of those cards. Shuffle the chosen cards into your library and put the rest into your hand.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text = "Search your library and graveyard for up to four creature cards with different names that each have mana value 3 or less and reveal them. An opponent chooses two of those cards. Shuffle the chosen cards into your library and put the rest onto the battlefield.";
    let found = compile("Sorcery", text).expect_err(text);
    assert!(found.contains("shuffle of a moved set"), "{found}");
}

/// Two players trade control of the creatures of each other (CR 701.12b).
#[test]
fn each_of_two_players_gains_the_other_players_creatures() {
    let text = "You and target opponent each gain control of all creatures the other controls until end of turn. Untap those creatures. Those creatures gain haste until end of turn.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// Each player's whole answer is tested: a greatest total power, or one
/// creature for each role of a party (CR 608.2d and 700.8d).
#[test]
fn each_player_chooses_a_set_under_a_condition() {
    for text in [
        "Each player chooses any number of creatures they control with total power 4 or less, then sacrifices all other creatures they control.",
        "Each player chooses a party from among creatures they control, then sacrifices the rest.",
    ] {
        compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// The controller names a number for each counter kind as the instruction
/// resolves (CR 608.2d). A choice whose least number is above zero from
/// several permanents at once is a different count and stays refused.
#[test]
fn counters_are_chosen_by_number() {
    for text in [
        "When this creature enters, choose one \u{2014}\n\u{2022} Remove X counters from target permanent, where X is the number of Elves you control.\n\u{2022} Target creature an opponent controls gets -X/-X until end of turn, where X is the number of Elves you control.",
        "{W}, {T}: Remove any number of counters from target creature you control. Activate only as a sorcery.",
        "{X}{B/P}: Remove up to X counters from target permanent. For each counter removed this way, this creature gets +1/+0 until end of turn. ({B/P} can be paid with either {B} or 2 life.)",
        "When this creature enters, put a hexproof counter on target creature. Then move any number of counters from among creatures you control onto that creature.",
    ] {
        compile("Creature \u{2014} Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
    let text = "Remove any number of counters from among permanents on the battlefield. You draw cards and lose life equal to the number of counters removed this way.";
    compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// An added end step follows the current one (CR 500.9).
#[test]
fn an_end_step_is_added_after_this_one() {
    let text = "At the beginning of your end step, exile target creature you control, then return it to the battlefield under its owner's control. Then if it's the first end step of the turn, there is an additional end step after this step.";
    compile("Creature \u{2014} Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// Upkeep steps that "you get" come each with its own beginning phase (CR
/// 500.10), as many as the event states.
#[test]
fn upkeep_steps_are_added_by_number() {
    let text = "Whenever this creature deals combat damage to a player, you get that many additional upkeep steps after this phase.";
    compile("Creature \u{2014} Bear", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}

/// A kicker that changes the divided total is elected before the targets
/// (rules 601.2b and 601.2d): the two totals are two forms of the spell.
#[test]
fn a_kicked_division_has_two_forms() {
    let text = "Kicker\u{2014}Sacrifice a land.\nPrevent the next 3 damage that would be dealt this turn to any number of targets, divided as you choose. If this spell was kicked, prevent the next 6 damage this way instead.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
}
