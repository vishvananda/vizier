//! Numbers and tests that a text reads of the game, and their near misses.
use super::CompilePath;

fn compile(text: &str) -> Result<String, String> {
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result
            .map(|card| format!("{:?}", card.abilities))
            .map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

fn lowers_with(text: &str, query: &str) {
    let program = compile(text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert!(program.contains(query), "{text}: {program}");
}

#[test]
fn some_player_with_more_is_one_extreme_read() {
    lowers_with(
        "When this creature enters, draw a card. Then if an opponent has more life than you, you gain 4 life.",
        "PlayerExtreme",
    );
    lowers_with(
        "When this creature enters, if you have no cards in hand, draw a card. Then if an opponent controls more lands than you, you gain 3 life.",
        "PlayerGroupExtreme",
    );
}

#[test]
fn one_number_over_several_players_is_one_read() {
    lowers_with(
        "At the beginning of your end step, if you have more life than an opponent, draw a card.",
        "PlayerExtreme",
    );
    lowers_with(
        "When this creature enters, you gain life equal to the greatest number of creatures an opponent controls.",
        "PlayerGroupExtreme",
    );
}

#[test]
fn a_fact_that_an_instruction_changes_is_read_at_that_instruction() {
    // The history would miss the loss that the first instruction causes if
    // the engine evaluated the whole program at once (rule 608.2c).
    let text = "When this creature enters, each opponent loses 1 life. Then if an opponent lost 3 or more life this turn, you draw a card.";
    let source = super::tests::probe_source("Creature", text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let [ability] = card.abilities.as_slice() else {
        panic!("one ability: {:?}", card.abilities);
    };
    assert!(
        vizier_rules::choice_prefix::reads_fact_after_change(&ability.program),
        "{:?}",
        ability.program
    );
}

#[test]
fn a_committed_crime_is_a_fact_of_the_turn() {
    lowers_with(
        "At the beginning of your end step, if you've committed a crime this turn, draw a card.",
        "PlayerFact",
    );
}

#[test]
fn a_devotion_to_two_colors_is_one_read() {
    lowers_with(
        "At the beginning of your upkeep, if your devotion to white and black is seven or greater, draw a card.",
        "ControllerDevotion",
    );
    // A guard reads a devotion where it changes no early layer (rule 700.5a).
    lowers_with(
        "As long as your devotion to white and black is seven or greater, this creature gets +2/+2.",
        "ModifyPowerToughness",
    );
    // A devotion reads no type, so it can guard a type change of layer 4.
    lowers_with(
        "As long as your devotion to white is less than five, this creature isn't a creature.",
        "ControllerDevotion",
    );
}
