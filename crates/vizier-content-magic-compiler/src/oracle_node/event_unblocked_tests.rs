use super::CompilePath;
use super::tests::probe_source;
use crate::{TriggerCapture, TriggerEventKind, TriggerSubject};

fn definition(text: &str) -> vizier_content_magic::TriggerDefinition {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source("Creature — Rogue", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    *catalog.abilities[0].trigger.clone().unwrap()
}

#[test]
fn an_unblocked_attacker_has_the_descriptions_of_a_declared_one() {
    use TriggerCapture::{AttackingPlayer, DefendingPlayer};
    use TriggerSubject::{Any, SimultaneousMatching, Source};
    for (text, subject, captures) in [
        (
            "Whenever this creature attacks a player and isn't blocked, that player loses 2 life.",
            Source,
            vec![DefendingPlayer],
        ),
        (
            "Whenever a creature you control attacks and isn't blocked, you gain 1 life.",
            Any,
            vec![],
        ),
        (
            "Whenever a Rogue you control attacks and isn't blocked, it gets +2/+1 until end of turn.",
            Any,
            vec![],
        ),
        (
            "Whenever a Rogue you control attacks a player and isn't blocked, that player loses 1 life.",
            Any,
            vec![DefendingPlayer],
        ),
        (
            "Whenever one or more creatures an opponent controls attack you and aren't blocked, that player draws a card.",
            SimultaneousMatching,
            vec![AttackingPlayer],
        ),
        (
            "Whenever two or more creatures an opponent controls attack you and aren't blocked, you draw a card.",
            SimultaneousMatching,
            vec![],
        ),
    ] {
        let trigger = definition(text);
        assert_eq!(trigger.event, TriggerEventKind::AttackerUnblocked, "{text}");
        assert_eq!(trigger.subject, subject, "{text}");
        assert_eq!(trigger.captures, captures, "{text}");
    }
}

#[test]
fn a_block_state_is_no_description_of_an_unblocked_attacker() {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let text = "Whenever a blocked creature attacks and isn't blocked, you gain 1 life.";
    let (_, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
    let reason = format!("{:?}", result.unwrap_err());
    assert!(
        reason.contains("block state during the declaration"),
        "{reason}"
    );
}
