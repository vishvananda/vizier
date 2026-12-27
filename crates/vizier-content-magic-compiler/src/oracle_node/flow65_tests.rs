//! Searches of several players that end with each card on top, and Learn
//! after other choices.
use super::CompilePath;
use super::tests::probe_source;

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
fn each_searcher_puts_the_own_card_on_top() {
    compile(
        "Sorcery",
        "Choose two target players. Each of them searches their library for a card, then shuffles \
         and puts that card on top.",
    )
    .unwrap();
}

#[test]
fn several_cards_of_one_searcher_on_top_stay_refused() {
    let error = compile(
        "Sorcery",
        "Choose two target players. Each of them searches their library for up to two cards, then \
         shuffles and puts those cards on top.",
    )
    .expect_err("an order among two cards");
    assert!(
        error.contains("order of several cards of each searcher"),
        "{error}"
    );
}

#[test]
fn learn_follows_the_choices_of_earlier_instructions() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Search your library for a basic Forest card, put that card onto the battlefield \
             tapped, then shuffle.\nLearn. (You may reveal a Lesson card you own from outside the \
             game and put it into your hand, or discard a card to draw a card.)",
        ),
        (
            "Instant",
            "Target creature blocks this turn if able. You may have it gain reach until end of \
             turn.\nLearn. (You may reveal a Lesson card you own from outside the game and put it \
             into your hand, or discard a card to draw a card.)",
        ),
        (
            "Instant",
            "Return target spell or permanent with mana value 1 or greater to its owner's \
             hand.\nLearn. (You may reveal a Lesson card you own from outside the game and put it \
             into your hand, or discard a card to draw a card.)",
        ),
    ] {
        compile(type_line, text).unwrap();
    }
}

#[test]
fn each_target_player_may_search_for_itself() {
    compile(
        "Sorcery",
        "Any number of target players may each search their library for a basic land card, put it \
         onto the battlefield under their control, then shuffle.",
    )
    .unwrap();
}

#[test]
fn another_player_of_your_choice_may_take_control() {
    compile(
        "Land",
        "{T}: Add {C}.\n{3}, {T}: Choose target permanent you control. Draw a card, then another \
         player of your choice may gain control of that permanent. Activate only as a sorcery.",
    )
    .unwrap();
}
