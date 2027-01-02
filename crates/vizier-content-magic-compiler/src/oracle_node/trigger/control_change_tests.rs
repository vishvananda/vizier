use super::super::CompilePath;
use super::super::tests::probe_source;
use crate::{TriggerControllerScope, TriggerEventKind, TriggerSubject};

fn admit(text: &str, subject: TriggerSubject, scope: TriggerControllerScope, described: bool) {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source("Enchantment", text), &rules);
    assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let trigger = catalog.abilities[0].trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::ControllerChanged, "{text}");
    assert_eq!(trigger.subject, subject, "{text}");
    assert_eq!(trigger.controller_scope, scope, "{text}");
    assert_eq!(trigger.object_filter.is_some(), described, "{text}");
    assert!(trigger.captures.is_empty(), "{text}");
}

#[test]
fn the_scope_names_the_player_who_gains_control() {
    use TriggerControllerScope::{OpponentOfSourceController, SourceController};
    for (text, subject, scope, described) in [
        (
            "Whenever an opponent gains control of a permanent from you, you gain 1 life.",
            TriggerSubject::Any,
            OpponentOfSourceController,
            true,
        ),
        (
            "Whenever an opponent gains control of a creature from you, you lose 1 life.",
            TriggerSubject::Any,
            OpponentOfSourceController,
            true,
        ),
        (
            "When you gain control of this enchantment from another player, draw a card.",
            TriggerSubject::Source,
            SourceController,
            false,
        ),
    ] {
        admit(text, subject, scope, described);
    }
}
